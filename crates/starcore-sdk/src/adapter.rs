//! Official `GameTelemetryService` client implementing `TelemetryAdapter`.
//!
//! One stream at a time. Auth is gRPC metadata `authorization: Bearer <pword>`
//! (`Bearer` is case-sensitive). The passphrase is never logged.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use starcore_core::error::CoreError;
use starcore_core::telemetry::{
    ContractDetails, GameActionResult, TelemetryAdapter, TelemetryPatch, TelemetrySnapshot, TelemetrySource,
    TriggerableActionInfo,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::service::Interceptor;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status};

use crate::map::{empty_sdk_snapshot, map_frame, trigger_status_name};
use crate::proto::v1::game_telemetry_service_client::GameTelemetryServiceClient;
use crate::proto::v1::{ListTriggerableActionsRequest, TelemetryStreamRequest, TriggerGameActionRequest};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RPC_TIMEOUT: Duration = Duration::from_secs(5);
const STALE_AFTER: Duration = Duration::from_secs(2);
const PASSPHRASE_MAX: usize = 128;
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub struct SdkConnectOpts {
    pub host: String,
    pub pword: String,
}

#[derive(Clone)]
struct Bearer {
    header: Option<MetadataValue<Ascii>>,
}

impl Bearer {
    fn from_pword(pword: &str) -> Result<Self, CoreError> {
        let trimmed = pword.trim();
        if trimmed.is_empty() {
            return Ok(Self { header: None });
        }
        if !trimmed.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            return Err(CoreError::Invalid(
                "Game Telemetry passphrase may hold only printable ASCII".into(),
            ));
        }
        if trimmed.len() > PASSPHRASE_MAX {
            return Err(CoreError::Invalid(format!(
                "Game Telemetry passphrase is longer than {PASSPHRASE_MAX} characters"
            )));
        }
        let mut value: MetadataValue<Ascii> = format!("Bearer {trimmed}")
            .parse()
            .map_err(|_| CoreError::Invalid("invalid passphrase metadata".into()))?;
        value.set_sensitive(true);
        Ok(Self { header: Some(value) })
    }
}

impl Interceptor for Bearer {
    fn call(&mut self, mut request: Request<()>) -> Result<Request<()>, Status> {
        if let Some(value) = &self.header {
            request.metadata_mut().insert("authorization", value.clone());
        }
        Ok(request)
    }
}

impl std::fmt::Debug for Bearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bearer(..)")
    }
}

type SdkClient = GameTelemetryServiceClient<tonic::service::interceptor::InterceptedService<Channel, Bearer>>;

struct SdkState {
    host: String,
    pword: String,
    snapshot: TelemetrySnapshot,
    latched_contract: Option<ContractDetails>,
    last_seq: u64,
    last_seq_at: Instant,
    channel: Option<Channel>,
}

impl SdkState {
    fn disconnected(status: &str) -> Self {
        Self {
            host: "127.0.0.1:2942".into(),
            pword: String::new(),
            snapshot: empty_sdk_snapshot(status),
            latched_contract: None,
            last_seq: 0,
            last_seq_at: Instant::now(),
            channel: None,
        }
    }
}

#[derive(Clone)]
struct Shared {
    inner: Arc<Mutex<SdkState>>,
    frames: broadcast::Sender<TelemetrySnapshot>,
}

pub struct SdkTelemetryAdapter {
    shared: Shared,
    session: Mutex<Option<JoinHandle<()>>>,
}

impl SdkTelemetryAdapter {
    pub fn new() -> Self {
        let (frames, _) = broadcast::channel(64);
        Self {
            shared: Shared {
                inner: Arc::new(Mutex::new(SdkState::disconnected("official SDK disconnected"))),
                frames,
            },
            session: Mutex::new(None),
        }
    }

    pub fn configure(&self, opts: SdkConnectOpts) {
        let mut st = self.shared.inner.lock().expect("sdk lock");
        st.host = opts.host;
        st.pword = opts.pword;
    }

    pub fn subscribe(&self) -> broadcast::Receiver<TelemetrySnapshot> {
        self.shared.frames.subscribe()
    }

    fn abort_session(&self) {
        if let Some(handle) = self.session.lock().expect("sdk session").take() {
            handle.abort();
        }
    }

    fn publish(shared: &Shared, snap: TelemetrySnapshot) {
        let _ = shared.frames.send(snap);
    }

    fn client(channel: Channel, pword: &str) -> Result<SdkClient, CoreError> {
        let bearer = Bearer::from_pword(pword)?;
        Ok(GameTelemetryServiceClient::with_interceptor(channel, bearer).max_decoding_message_size(MAX_MESSAGE_BYTES))
    }

    async fn open_channel(host: &str, pword: &str) -> Result<Channel, CoreError> {
        let _ = Bearer::from_pword(pword)?;
        let uri = sdk_http_uri(host);
        Endpoint::from_shared(uri)
            .map_err(|e| CoreError::Invalid(format!("invalid SDK host: {e}")))?
            .connect_timeout(CONNECT_TIMEOUT)
            .connect()
            .await
            .map_err(|e| CoreError::Message(format!("cannot reach GameTelemetryService: {e}")))
    }
}

/// GameTelemetryService is documented on IPv4 loopback `127.0.0.1:2942`.
/// Windows resolves `localhost` to `::1` first; the game does not listen there.
pub(crate) fn canonicalize_sdk_host(host: &str) -> String {
    let h = host.trim();
    let h = h
        .strip_prefix("http://")
        .or_else(|| h.strip_prefix("https://"))
        .unwrap_or(h);
    let (name, rest) = match h.rsplit_once(':') {
        Some((n, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => (n, format!(":{port}")),
        _ => (h, String::new()),
    };
    let name = match name {
        "localhost" | "[::1]" | "::1" => "127.0.0.1",
        other => other,
    };
    format!("{name}{rest}")
}

fn sdk_http_uri(host: &str) -> String {
    format!("http://{}", canonicalize_sdk_host(host))
}

impl Default for SdkTelemetryAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl Shared {
    fn set_status(&self, connected: bool, stale: bool, status: impl Into<String>) {
        let mut st = self.inner.lock().expect("sdk lock");
        st.snapshot.meta.connected = connected;
        st.snapshot.meta.simulated = false;
        st.snapshot.meta.source = TelemetrySource::OfficialSdk;
        st.snapshot.meta.stale = stale;
        st.snapshot.meta.adapter_status = status.into();
        if !connected {
            st.channel = None;
        }
        let snap = st.snapshot.clone();
        drop(st);
        SdkTelemetryAdapter::publish(self, snap);
    }

    fn ingest_frame(&self, frame: crate::proto::v1::TelemetryStreamResponse) {
        let mut st = self.inner.lock().expect("sdk lock");
        let seq = frame.header.as_ref().map(|h| h.sequence).unwrap_or(0);
        if seq != st.last_seq {
            st.last_seq = seq;
            st.last_seq_at = Instant::now();
        }
        let (mut snap, latch) = map_frame(&frame, st.latched_contract.clone());
        st.latched_contract = latch;
        snap.meta.connected = true;
        snap.meta.simulated = false;
        snap.meta.source = TelemetrySource::OfficialSdk;
        snap.meta.stale = st.last_seq_at.elapsed() >= STALE_AFTER;
        snap.meta.adapter_status = if snap.meta.stale {
            "stream frozen (sequence not increasing)".into()
        } else {
            "live GameTelemetryService".into()
        };
        st.snapshot = snap.clone();
        drop(st);
        SdkTelemetryAdapter::publish(self, snap);
    }

    fn mark_stale_if_frozen(&self) {
        let mut st = self.inner.lock().expect("sdk lock");
        if !st.snapshot.meta.connected {
            return;
        }
        if st.last_seq_at.elapsed() >= STALE_AFTER && !st.snapshot.meta.stale {
            st.snapshot.meta.stale = true;
            st.snapshot.meta.adapter_status = "stream frozen (sequence not increasing)".into();
            let snap = st.snapshot.clone();
            drop(st);
            SdkTelemetryAdapter::publish(self, snap);
        }
    }
}

async fn run_stream(shared: Shared, mut channel: Channel, host: String, pword: String) {
    let mut backoff = Duration::from_millis(500);
    loop {
        match stream_once(&shared, channel.clone(), &pword).await {
            StreamEnd::Unauthenticated => {
                shared.set_status(
                    false,
                    false,
                    "UNAUTHENTICATED: copy a new Game Telemetry passphrase (pword) from the game",
                );
                return;
            }
            StreamEnd::Ended(msg) => {
                shared.set_status(false, true, msg);
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(5));
                match SdkTelemetryAdapter::open_channel(&host, &pword).await {
                    Ok(ch) => {
                        {
                            let mut st = shared.inner.lock().expect("sdk lock");
                            st.channel = Some(ch.clone());
                        }
                        channel = ch;
                    }
                    Err(e) => {
                        shared.set_status(false, false, e.to_string());
                    }
                }
            }
        }
    }
}

async fn stream_once(shared: &Shared, channel: Channel, pword: &str) -> StreamEnd {
    let mut client = match SdkTelemetryAdapter::client(channel, pword) {
        Ok(c) => c,
        Err(e) => return StreamEnd::Ended(e.to_string()),
    };
    let mut stream = match client.telemetry_stream(TelemetryStreamRequest {}).await {
        Ok(r) => r.into_inner(),
        Err(status) => return classify_status(status),
    };
    shared.set_status(true, false, "live GameTelemetryService");
    loop {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(400)) => {
                shared.mark_stale_if_frozen();
            }
            msg = stream.message() => {
                match msg {
                    Ok(Some(frame)) => shared.ingest_frame(frame),
                    Ok(None) => return StreamEnd::Ended("telemetry stream closed".into()),
                    Err(status) => return classify_status(status),
                }
            }
        }
    }
}

enum StreamEnd {
    Unauthenticated,
    Ended(String),
}

fn classify_status(status: Status) -> StreamEnd {
    match status.code() {
        tonic::Code::Unauthenticated => StreamEnd::Unauthenticated,
        tonic::Code::ResourceExhausted => {
            StreamEnd::Ended("RESOURCE_EXHAUSTED: Game Telemetry rejected a burst of passphrases; retry shortly".into())
        }
        tonic::Code::Unavailable => StreamEnd::Ended(format!(
            "UNAVAILABLE: Game Telemetry is not ready ({})",
            status.message()
        )),
        _ => StreamEnd::Ended(format!("gRPC {}: {}", status.code(), status.message())),
    }
}

#[async_trait]
impl TelemetryAdapter for SdkTelemetryAdapter {
    fn source(&self) -> TelemetrySource {
        TelemetrySource::OfficialSdk
    }

    fn status(&self) -> String {
        self.shared
            .inner
            .lock()
            .expect("sdk lock")
            .snapshot
            .meta
            .adapter_status
            .clone()
    }

    async fn connect(&self) -> Result<(), CoreError> {
        self.disconnect().await?;
        let (host, pword) = {
            let st = self.shared.inner.lock().expect("sdk lock");
            (st.host.clone(), st.pword.clone())
        };
        let channel = match Self::open_channel(&host, &pword).await {
            Ok(channel) => channel,
            Err(e) => {
                self.shared.set_status(false, false, e.to_string());
                return Err(e);
            }
        };
        {
            let mut st = self.shared.inner.lock().expect("sdk lock");
            st.channel = Some(channel.clone());
            st.snapshot.meta.connected = true;
            st.snapshot.meta.simulated = false;
            st.snapshot.meta.stale = false;
            st.snapshot.meta.source = TelemetrySource::OfficialSdk;
            st.snapshot.meta.adapter_status = format!("connecting to {host}");
            st.last_seq_at = Instant::now();
        }
        let shared = self.shared.clone();
        let handle = tokio::spawn(run_stream(shared, channel, host, pword));
        *self.session.lock().expect("sdk session") = Some(handle);
        Ok(())
    }

    async fn disconnect(&self) -> Result<(), CoreError> {
        self.abort_session();
        {
            let mut st = self.shared.inner.lock().expect("sdk lock");
            st.channel = None;
            st.latched_contract = None;
            st.snapshot = empty_sdk_snapshot("official SDK disconnected");
        }
        Self::publish(&self.shared, empty_sdk_snapshot("official SDK disconnected"));
        Ok(())
    }

    fn snapshot(&self) -> TelemetrySnapshot {
        self.shared.inner.lock().expect("sdk lock").snapshot.clone()
    }

    async fn apply_sim_patch(&self, _patch: TelemetryPatch) -> Result<TelemetrySnapshot, CoreError> {
        Err(CoreError::NotImplemented(
            "cannot patch live game telemetry; switch to the simulator".into(),
        ))
    }

    async fn list_triggerable_actions(&self) -> Result<Vec<TriggerableActionInfo>, CoreError> {
        let (channel, pword) = {
            let st = self.shared.inner.lock().expect("sdk lock");
            (
                st.channel
                    .clone()
                    .ok_or_else(|| CoreError::Message("official SDK is not connected".into()))?,
                st.pword.clone(),
            )
        };
        let mut client = Self::client(channel, &pword)?;
        let response = tokio::time::timeout(
            RPC_TIMEOUT,
            client.list_triggerable_actions(ListTriggerableActionsRequest {}),
        )
        .await
        .map_err(|_| CoreError::Message("ListTriggerableActions timed out".into()))?
        .map_err(|e| CoreError::Message(format!("ListTriggerableActions: {e}")))?;
        Ok(response
            .into_inner()
            .actions
            .into_iter()
            .map(|a| TriggerableActionInfo {
                action_name: a.action_name,
                category: a.category,
                holdable: a.holdable,
            })
            .collect())
    }

    async fn trigger_game_action(
        &self,
        action_name: &str,
        hold_ms: Option<u32>,
    ) -> Result<GameActionResult, CoreError> {
        let (channel, pword) = {
            let st = self.shared.inner.lock().expect("sdk lock");
            (
                st.channel
                    .clone()
                    .ok_or_else(|| CoreError::Message("official SDK is not connected".into()))?,
                st.pword.clone(),
            )
        };
        let mut client = Self::client(channel, &pword)?;
        let response = tokio::time::timeout(
            RPC_TIMEOUT,
            client.trigger_game_action(TriggerGameActionRequest {
                action_name: action_name.to_string(),
                hold_ms: hold_ms.filter(|ms| *ms > 0),
            }),
        )
        .await
        .map_err(|_| CoreError::Message("TriggerGameAction timed out".into()))?
        .map_err(|e| CoreError::Message(format!("TriggerGameAction: {e}")))?;
        let inner = response.into_inner();
        Ok(GameActionResult {
            status: trigger_status_name(inner.status),
            message: inner.message,
        })
    }
}
