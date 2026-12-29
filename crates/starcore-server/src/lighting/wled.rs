//! WLED HTTP/JSON adapter (`GET /json`, `POST /json/state`).

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use starcore_core::error::CoreError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::backend::{BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend, LightingConfig};
use super::color::{brightness_u8, wled_fx, wled_speed};
use super::{AppliedEffect, EffectKind, ZoneInfo};

const IO_TIMEOUT: Duration = Duration::from_millis(1500);

pub struct WledBackend {
    hosts: Mutex<Vec<String>>,
    enabled: Mutex<bool>,
}

impl WledBackend {
    pub fn new() -> Self {
        Self {
            hosts: Mutex::new(Vec::new()),
            enabled: Mutex::new(true),
        }
    }
}

impl Default for WledBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LightingBackend for WledBackend {
    fn adapter_id(&self) -> &'static str {
        "wled"
    }

    fn configure(&self, cfg: &LightingConfig) {
        *self.hosts.lock().unwrap() = cfg.wled_hosts.clone();
        *self.enabled.lock().unwrap() = cfg.wled_enabled;
    }

    async fn discover(&self) -> DiscoverOutcome {
        if !*self.enabled.lock().unwrap() {
            return DiscoverOutcome {
                devices: vec![],
                bridges: vec![BridgeStatus {
                    id: "wled".into(),
                    name: "WLED".into(),
                    adapter: "wled".into(),
                    host: String::new(),
                    connected: false,
                    implemented: true,
                    error: Some("WLED adapter disabled in settings".into()),
                    device_count: 0,
                }],
            };
        }
        let hosts = self.hosts.lock().unwrap().clone();
        if hosts.is_empty() {
            return DiscoverOutcome {
                devices: vec![],
                bridges: vec![BridgeStatus {
                    id: "wled".into(),
                    name: "WLED".into(),
                    adapter: "wled".into(),
                    host: String::new(),
                    connected: false,
                    implemented: true,
                    error: Some("no WLED hosts configured".into()),
                    device_count: 0,
                }],
            };
        }
        let mut devices = Vec::new();
        let mut bridges = Vec::new();
        for host in hosts {
            match probe_host(host).await {
                Ok((dev, bridge)) => {
                    devices.push(dev);
                    bridges.push(bridge);
                }
                Err((host, err)) => {
                    bridges.push(BridgeStatus {
                        id: format!("wled:{host}"),
                        name: format!("WLED ({host})"),
                        adapter: "wled".into(),
                        host,
                        connected: false,
                        implemented: true,
                        error: Some(err),
                        device_count: 0,
                    });
                }
            }
        }
        DiscoverOutcome { devices, bridges }
    }

    async fn apply(
        &self,
        handle: &DeviceHandle,
        zone: Option<&str>,
        effect: &AppliedEffect,
        frame_rgb: [u8; 3],
    ) -> Result<(), CoreError> {
        let DeviceHandle::Wled { endpoint, segments } = handle else {
            return Err(CoreError::msg("WLED apply on non-WLED handle"));
        };
        let off = matches!(effect.kind, EffectKind::Off);
        let mut segs = Vec::new();
        let target: Vec<u8> = if let Some(z) = zone {
            let id = parse_seg(z).ok_or_else(|| CoreError::msg(format!("unknown WLED zone {z}")))?;
            vec![id]
        } else if segments.is_empty() {
            vec![0]
        } else {
            segments.clone()
        };
        for id in target {
            segs.push(json!({
                "id": id,
                "col": [[frame_rgb[0], frame_rgb[1], frame_rgb[2]]],
                "fx": if off { 0 } else { wled_fx(effect.kind) },
                "sx": wled_speed(effect.speed_ms),
                "on": !off,
            }));
        }
        let body = json!({
            "on": !off,
            "bri": if off { 0 } else { brightness_u8(effect.brightness).max(1) },
            "seg": segs,
        });
        let (_status, raw) = http_json(endpoint, "POST", "/json/state", Some(&body.to_string())).await?;
        let _ = raw;
        Ok(())
    }
}

async fn probe_host(raw: String) -> Result<(DiscoveredDevice, BridgeStatus), (String, String)> {
    let endpoint = parse_endpoint(&raw).map_err(|e| (raw.clone(), e))?;
    let (_status, body) = http_json(&endpoint, "GET", "/json", None)
        .await
        .map_err(|e| (endpoint.clone(), e.to_string()))?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| (endpoint.clone(), e.to_string()))?;
    let name = v
        .pointer("/info/name")
        .and_then(|x| x.as_str())
        .unwrap_or("WLED")
        .to_string();
    let led_count = v.pointer("/info/leds/count").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let mut segments = Vec::new();
    let mut zones = Vec::new();
    if let Some(arr) = v.pointer("/state/seg").and_then(|x| x.as_array()) {
        for (i, seg) in arr.iter().enumerate() {
            let id = seg.get("id").and_then(|x| x.as_u64()).unwrap_or(i as u64) as u8;
            let len = seg
                .get("len")
                .and_then(|x| x.as_u64())
                .or_else(|| {
                    let start = seg.get("start").and_then(|x| x.as_u64())?;
                    let stop = seg.get("stop").and_then(|x| x.as_u64())?;
                    Some(stop.saturating_sub(start))
                })
                .unwrap_or(led_count as u64) as u32;
            segments.push(id);
            zones.push(ZoneInfo {
                id: format!("seg-{id}"),
                name: format!("Segment {id}"),
                led_count: len,
            });
        }
    }
    if zones.is_empty() {
        segments.push(0);
        zones.push(ZoneInfo {
            id: "seg-0".into(),
            name: "Segment 0".into(),
            led_count,
        });
    }
    let id = format!("wled:{endpoint}");
    let device = DiscoveredDevice {
        id: id.clone(),
        name,
        kind: "led_strip".into(),
        adapter: "wled".into(),
        implemented: true,
        connected: true,
        stub_reason: None,
        software_animation: false,
        zones,
        handle: DeviceHandle::Wled {
            endpoint: endpoint.clone(),
            segments,
        },
    };
    let bridge = BridgeStatus {
        id,
        name: format!("WLED ({endpoint})"),
        adapter: "wled".into(),
        host: endpoint,
        connected: true,
        implemented: true,
        error: None,
        device_count: 1,
    };
    Ok((device, bridge))
}

fn parse_seg(zone: &str) -> Option<u8> {
    let z = zone.trim();
    if let Some(rest) = z.strip_prefix("seg-") {
        return rest.parse().ok();
    }
    if let Some(rest) = z.strip_prefix("seg") {
        return rest.trim_start_matches(|c: char| c == '-' || c == ' ').parse().ok();
    }
    z.parse().ok()
}

pub(crate) fn parse_endpoint(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("empty WLED host".into());
    }
    if s.starts_with("https://") {
        return Err("WLED HTTPS is not supported; use http://host or host:port".into());
    }
    let s = s.strip_prefix("http://").unwrap_or(s);
    let s = s.split('/').next().unwrap_or(s);
    if s.contains(':') {
        Ok(s.to_string())
    } else {
        Ok(format!("{s}:80"))
    }
}

async fn http_json(hostport: &str, method: &str, path: &str, body: Option<&str>) -> Result<(u16, Vec<u8>), CoreError> {
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {hostport}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let mut stream = timeout(IO_TIMEOUT, TcpStream::connect(hostport))
        .await
        .map_err(|_| CoreError::msg(format!("WLED connect timeout ({hostport})")))?
        .map_err(|e| CoreError::msg(format!("WLED connect {hostport}: {e}")))?;
    timeout(IO_TIMEOUT, stream.write_all(req.as_bytes()))
        .await
        .map_err(|_| CoreError::msg("WLED write timeout"))?
        .map_err(|e| CoreError::msg(format!("WLED write: {e}")))?;
    let _ = stream.shutdown().await;
    let mut buf = Vec::new();
    timeout(IO_TIMEOUT, stream.read_to_end(&mut buf))
        .await
        .map_err(|_| CoreError::msg("WLED read timeout"))?
        .map_err(|e| CoreError::msg(format!("WLED read: {e}")))?;
    let text = String::from_utf8_lossy(&buf);
    let (head, rest) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| CoreError::msg("WLED malformed HTTP"))?;
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status != 200 && status != 204 {
        return Err(CoreError::msg(format!("WLED HTTP {status}")));
    }
    Ok((status, rest.as_bytes().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn endpoint_parsing() {
        assert_eq!(parse_endpoint("192.168.1.20").unwrap(), "192.168.1.20:80");
        assert_eq!(parse_endpoint("http://192.168.1.20/").unwrap(), "192.168.1.20:80");
        assert_eq!(
            parse_endpoint("http://192.168.1.20:8080/json").unwrap(),
            "192.168.1.20:8080"
        );
        assert!(parse_endpoint("https://192.168.1.20").is_err());
    }

    async fn mock_wled(listener: TcpListener, posted: std::sync::Arc<Mutex<String>>) {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = if req.starts_with("GET /json ") {
                json!({
                    "state": {"on": true, "bri": 128, "seg": [{"id": 0, "start": 0, "stop": 30, "len": 30}]},
                    "info": {"name": "Cockpit Strip", "leds": {"count": 30}}
                })
                .to_string()
            } else {
                if let Some((_, rest)) = req.split_once("\r\n\r\n") {
                    *posted.lock().unwrap() = rest.trim_end_matches('\0').trim().to_string();
                }
                "{}".into()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    }

    #[tokio::test]
    async fn discover_and_apply_against_mock() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let posted = std::sync::Arc::new(Mutex::new(String::new()));
        let posted2 = posted.clone();
        tokio::spawn(async move {
            mock_wled(listener, posted2).await;
        });
        let backend = WledBackend::new();
        backend.configure(&LightingConfig {
            openrgb_host: "127.0.0.1:6742".into(),
            openrgb_enabled: false,
            wled_hosts: vec![addr.to_string()],
            wled_enabled: true,
        });
        let out = backend.discover().await;
        assert_eq!(out.devices.len(), 1, "{:?}", out.bridges);
        assert_eq!(out.devices[0].name, "Cockpit Strip");
        assert_eq!(out.devices[0].zones[0].led_count, 30);
        let effect = AppliedEffect {
            kind: EffectKind::Pulse,
            color: "#00ff88".into(),
            brightness: 1.0,
            speed_ms: 500,
        };
        backend
            .apply(&out.devices[0].handle, None, &effect, [0, 255, 136])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        let body = posted.lock().unwrap().clone();
        assert!(body.contains("\"fx\":2"), "{body}");
        assert!(body.contains("0,255,136") || body.contains("[0, 255, 136]"), "{body}");
    }
}
