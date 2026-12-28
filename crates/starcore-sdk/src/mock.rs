//! In-process `GameTelemetryService` used by unit tests. Not a live game.

use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::Stream;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use crate::proto::v1::game_telemetry_service_server::{GameTelemetryService, GameTelemetryServiceServer};
use crate::proto::v1::{
    ActorFrame, ActorVitals, FrameHeader, GameFrame, GameState, Gauge, ListTriggerableActionsRequest,
    ListTriggerableActionsResponse, TelemetryStreamRequest, TelemetryStreamResponse,
    TriggerGameActionRequest, TriggerGameActionResponse, TriggerGameActionStatus, TriggerableAction,
    VehicleFlight, VehicleFlightInstruments, VehicleFlightState, VehicleFrame, VehicleState,
    VehicleType,
};

#[derive(Clone)]
pub struct FakeGame {
    pub pword: String,
    frames: Arc<Mutex<Vec<TelemetryStreamResponse>>>,
    /// When true, every streamed frame repeats the first sequence number (frozen stream).
    pub freeze: bool,
    pub actions: Vec<TriggerableAction>,
    pub triggered: Arc<Mutex<Vec<(String, Option<u32>)>>>,
    pub connections: Arc<AtomicU32>,
}

impl FakeGame {
    pub fn new(pword: impl Into<String>) -> Self {
        Self {
            pword: pword.into(),
            frames: Arc::new(Mutex::new(vec![sample_frame(1, 0.42, Some(12_000.0))])),
            freeze: false,
            actions: vec![TriggerableAction {
                action_name: "v_deploy_landing_system".into(),
                category: "flight".into(),
                holdable: false,
            }],
            triggered: Arc::new(Mutex::new(Vec::new())),
            connections: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn with_frames(mut self, frames: Vec<TelemetryStreamResponse>) -> Self {
        self.frames = Arc::new(Mutex::new(frames));
        self
    }

    pub fn freeze(mut self) -> Self {
        self.freeze = true;
        self
    }

    fn check_auth<T>(&self, req: &Request<T>) -> Result<(), Status> {
        let got = req.metadata().get("authorization").and_then(|v| v.to_str().ok());
        let expected = format!("Bearer {}", self.pword);
        if got != Some(expected.as_str()) {
            return Err(Status::unauthenticated("wrong or missing passphrase"));
        }
        Ok(())
    }
}

pub fn sample_frame(sequence: u64, hydrogen: f32, altitude: Option<f32>) -> TelemetryStreamResponse {
    TelemetryStreamResponse {
        header: Some(FrameHeader {
            sequence,
            game_time_unix_ms: 1_700_000_000_000 + sequence as i64,
        }),
        game: Some(GameFrame {
            state: GameState::InGame as i32,
            menu_open: false,
            game_mode: "SC_Default".into(),
            debug: None,
        }),
        vehicle: Some(VehicleFrame {
            state: Some(VehicleState {
                name: "RSI Aurora Mk I MR".into(),
                class_name: "RSI_Aurora_MR".into(),
                manufacturer: "Roberts Space Industries".into(),
                r#type: VehicleType::Spaceship as i32,
                lights_enabled: true,
                health: Some(1.0),
                flight: Some(VehicleFlight {
                    state: Some(VehicleFlightState {
                        is_landed: false,
                        gear: None,
                        vtol: None,
                        transformation: None,
                    }),
                    settings: None,
                    instruments: Some(VehicleFlightInstruments {
                        speed: 80.0,
                        hydrogen_fuel: hydrogen,
                        quantum_fuel: Some(0.5),
                        g_meter: None,
                        boost: None,
                        altitude,
                        radar_altitude: 100.0,
                        vertical_speed_indicator: 0.0,
                        atmospheric_density: 1.0,
                        heading: 10.0,
                    }),
                }),
                doors: None,
                annunciators: None,
                power: None,
                shields: None,
                master_mode: None,
                quantum_travel: None,
            }),
        }),
        actor: Some(ActorFrame {
            vitals: Some(ActorVitals {
                health: Some(Gauge {
                    current: 100.0,
                    max: 100.0,
                }),
                oxygen: Some(Gauge {
                    current: 100.0,
                    max: 100.0,
                }),
                hunger: None,
                thirst: None,
                body_temperature: None,
                heart_rate: 72.0,
                gravity: 1.0,
                pressure: 1.0,
                intoxication_level: 0,
            }),
            state: None,
            environment: None,
        }),
        weapons: None,
        events: None,
        force_feedback: None,
        turret: None,
    }
}

pub fn menu_frame(sequence: u64) -> TelemetryStreamResponse {
    TelemetryStreamResponse {
        header: Some(FrameHeader {
            sequence,
            game_time_unix_ms: 1_700_000_000_000,
        }),
        game: Some(GameFrame {
            state: GameState::FrontEnd as i32,
            menu_open: false,
            game_mode: String::new(),
            debug: None,
        }),
        vehicle: None,
        actor: None,
        weapons: None,
        events: None,
        force_feedback: None,
        turret: None,
    }
}

#[tonic::async_trait]
impl GameTelemetryService for FakeGame {
    type TelemetryStreamStream =
        Pin<Box<dyn Stream<Item = Result<TelemetryStreamResponse, Status>> + Send + 'static>>;

    async fn telemetry_stream(
        &self,
        request: Request<TelemetryStreamRequest>,
    ) -> Result<Response<Self::TelemetryStreamStream>, Status> {
        self.check_auth(&request)?;
        self.connections.fetch_add(1, Ordering::SeqCst);
        let frames = self.frames.lock().expect("frames").clone();
        let freeze = self.freeze;
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(async move {
            for (i, mut frame) in frames.into_iter().enumerate() {
                if freeze {
                    if let Some(h) = frame.header.as_mut() {
                        h.sequence = 1;
                    }
                } else if let Some(h) = frame.header.as_mut() {
                    if h.sequence == 0 {
                        h.sequence = (i as u64) + 1;
                    }
                }
                if tx.send(Ok(frame)).await.is_err() {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            // Keep the gRPC stream open: a closed stream is not a lost TCP connection,
            // but StarCore treats end-of-stream as disconnect. Tests need a live channel
            // for ListTriggerableActions / TriggerGameAction.
            loop {
                if freeze {
                    let mut frame = sample_frame(1, 0.42, Some(100.0));
                    if let Some(h) = frame.header.as_mut() {
                        h.sequence = 1;
                    }
                    if tx.send(Ok(frame)).await.is_err() {
                        return;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        });
        let stream: Self::TelemetryStreamStream = Box::pin(ReceiverStream::new(rx));
        Ok(Response::new(stream))
    }

    async fn trigger_game_action(
        &self,
        request: Request<TriggerGameActionRequest>,
    ) -> Result<Response<TriggerGameActionResponse>, Status> {
        self.check_auth(&request)?;
        let body = request.into_inner();
        self.triggered
            .lock()
            .expect("triggered")
            .push((body.action_name.clone(), body.hold_ms));
        Ok(Response::new(TriggerGameActionResponse {
            status: TriggerGameActionStatus::Ok as i32,
            message: String::new(),
        }))
    }

    async fn list_triggerable_actions(
        &self,
        request: Request<ListTriggerableActionsRequest>,
    ) -> Result<Response<ListTriggerableActionsResponse>, Status> {
        self.check_auth(&request)?;
        Ok(Response::new(ListTriggerableActionsResponse {
            actions: self.actions.clone(),
        }))
    }
}

pub async fn serve_fake(game: FakeGame) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fake sdk");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        Server::builder()
            .add_service(GameTelemetryServiceServer::new(game))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .expect("fake sdk server");
    });
    addr
}
