//! OpenRGB SDK client (TCP, default 127.0.0.1:6742).
//!
//! Speaks protocol versions 0–4 (negotiated). See OpenRGB `Documentation/OpenRGBSDK.md`.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use starcore_core::error::CoreError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::backend::{
    BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend, LightingConfig, OpenRgbZoneHandle,
};
use super::color::scale;
use super::{AppliedEffect, EffectKind, ZoneInfo};

const MAGIC: &[u8; 4] = b"ORGB";
const CLIENT_PROTOCOL: u32 = 4;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
const IO_TIMEOUT: Duration = Duration::from_millis(2000);
const MAX_PACKET: u32 = 8 * 1024 * 1024;

const REQUEST_CONTROLLER_COUNT: u32 = 0;
const REQUEST_CONTROLLER_DATA: u32 = 1;
const REQUEST_PROTOCOL_VERSION: u32 = 40;
const SET_CLIENT_NAME: u32 = 50;
const UPDATELEDS: u32 = 1050;
const UPDATEZONELEDS: u32 = 1051;
const SETCUSTOMMODE: u32 = 1100;

pub struct OpenRgbBackend {
    host: Mutex<String>,
    enabled: Mutex<bool>,
    conn: tokio::sync::Mutex<Option<OpenRgbConn>>,
}

struct OpenRgbConn {
    stream: TcpStream,
    protocol: u32,
    custom_mode: HashSet<u32>,
}

impl OpenRgbBackend {
    pub fn new() -> Self {
        Self {
            host: Mutex::new("127.0.0.1:6742".into()),
            enabled: Mutex::new(true),
            conn: tokio::sync::Mutex::new(None),
        }
    }

    fn host(&self) -> String {
        self.host.lock().unwrap().clone()
    }

    fn enabled(&self) -> bool {
        *self.enabled.lock().unwrap()
    }

    async fn ensure_conn(&self) -> Result<tokio::sync::MutexGuard<'_, Option<OpenRgbConn>>, CoreError> {
        let mut guard = self.conn.lock().await;
        if guard.is_none() {
            *guard = Some(self.connect().await?);
        }
        Ok(guard)
    }

    async fn connect(&self) -> Result<OpenRgbConn, CoreError> {
        let host = self.host();
        let stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(&host))
            .await
            .map_err(|_| CoreError::msg(format!("OpenRGB connect timeout ({host})")))?
            .map_err(|e| CoreError::msg(format!("OpenRGB connect {host}: {e}")))?;
        stream.set_nodelay(true).ok();
        let mut conn = OpenRgbConn {
            stream,
            protocol: 0,
            custom_mode: HashSet::new(),
        };
        conn.handshake().await?;
        Ok(conn)
    }
}

impl Default for OpenRgbBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LightingBackend for OpenRgbBackend {
    fn adapter_id(&self) -> &'static str {
        "openrgb"
    }

    fn configure(&self, cfg: &LightingConfig) {
        *self.host.lock().unwrap() = cfg.openrgb_host.clone();
        *self.enabled.lock().unwrap() = cfg.openrgb_enabled;
        if let Ok(mut g) = self.conn.try_lock() {
            *g = None;
        }
    }

    async fn discover(&self) -> DiscoverOutcome {
        {
            let mut g = self.conn.lock().await;
            *g = None;
        }
        let host = self.host();
        if !self.enabled() {
            return DiscoverOutcome {
                devices: vec![],
                bridges: vec![bridge(&host, false, Some("OpenRGB adapter disabled in settings"), 0)],
            };
        }
        match self.list_controllers().await {
            Ok(devices) => {
                let n = devices.len();
                DiscoverOutcome {
                    devices,
                    bridges: vec![bridge(&host, true, None, n)],
                }
            }
            Err(e) => DiscoverOutcome {
                devices: vec![],
                bridges: vec![bridge(&host, false, Some(&e.to_string()), 0)],
            },
        }
    }

    async fn apply(
        &self,
        handle: &DeviceHandle,
        zone: Option<&str>,
        effect: &AppliedEffect,
        frame_rgb: [u8; 3],
    ) -> Result<(), CoreError> {
        if !self.enabled() {
            return Err(CoreError::msg("OpenRGB adapter disabled"));
        }
        let DeviceHandle::OpenRgb {
            dev_id,
            led_count,
            zones,
        } = handle
        else {
            return Err(CoreError::msg("OpenRGB apply on non-OpenRGB handle"));
        };
        let mut guard = self.ensure_conn().await?;
        let conn = guard.as_mut().ok_or_else(|| CoreError::msg("OpenRGB not connected"))?;
        if let Err(e) = conn.set_custom_mode(*dev_id).await {
            *guard = None;
            return Err(e);
        }
        let color = if matches!(effect.kind, EffectKind::Off) {
            [0, 0, 0]
        } else {
            frame_rgb
        };
        let result = if let Some(zone_id) = zone {
            let z = zones
                .iter()
                .find(|z| z.id == zone_id || z.id == format!("z{}", z.index) || z.id.eq_ignore_ascii_case(zone_id))
                .ok_or_else(|| CoreError::msg(format!("unknown OpenRGB zone {zone_id}")))?;
            let colors = zone_colors(effect, color, z.led_count);
            conn.update_zone_leds(*dev_id, z.index, &colors).await
        } else {
            let colors = device_colors(effect, color, *led_count, zones);
            conn.update_leds(*dev_id, &colors).await
        };
        if result.is_err() {
            *guard = None;
        }
        result
    }
}

impl OpenRgbBackend {
    async fn list_controllers(&self) -> Result<Vec<DiscoveredDevice>, CoreError> {
        let mut guard = self.ensure_conn().await?;
        let conn = guard.as_mut().ok_or_else(|| CoreError::msg("OpenRGB not connected"))?;
        let (count, ids) = conn.controller_count().await?;
        let mut devices = Vec::new();
        for i in 0..count {
            let dev_id = ids.get(i as usize).copied().unwrap_or(i);
            let parsed = conn.controller_data(dev_id).await?;
            devices.push(parsed.into_device(dev_id));
        }
        Ok(devices)
    }
}

impl OpenRgbConn {
    async fn handshake(&mut self) -> Result<(), CoreError> {
        self.write_packet(0, REQUEST_PROTOCOL_VERSION, &CLIENT_PROTOCOL.to_le_bytes())
            .await?;
        match timeout(IO_TIMEOUT, self.read_packet()).await {
            Ok(Ok((_dev, id, data))) if id == REQUEST_PROTOCOL_VERSION && data.len() >= 4 => {
                let server = u32::from_le_bytes(data[0..4].try_into().unwrap());
                self.protocol = server.min(CLIENT_PROTOCOL);
            }
            _ => {
                // Protocol 0 servers do not answer this packet.
                self.protocol = 0;
            }
        }
        let mut name = b"StarCore".to_vec();
        name.push(0);
        self.write_packet(0, SET_CLIENT_NAME, &name).await?;
        Ok(())
    }

    async fn controller_count(&mut self) -> Result<(u32, Vec<u32>), CoreError> {
        self.write_packet(0, REQUEST_CONTROLLER_COUNT, &[]).await?;
        let (_dev, id, data) = timeout(IO_TIMEOUT, self.read_packet())
            .await
            .map_err(|_| CoreError::msg("OpenRGB controller count timeout"))?
            .map_err(|e| CoreError::msg(format!("OpenRGB controller count: {e}")))?;
        if id != REQUEST_CONTROLLER_COUNT {
            return Err(CoreError::msg(format!(
                "OpenRGB unexpected packet {id} (wanted controller count)"
            )));
        }
        if data.len() < 4 {
            return Err(CoreError::msg("OpenRGB controller count truncated"));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap());
        // Protocol 6 would append unique IDs; we negotiate ≤4 so index 0..count-1.
        let ids: Vec<u32> = (0..count).collect();
        Ok((count, ids))
    }

    async fn controller_data(&mut self, dev_id: u32) -> Result<ParsedController, CoreError> {
        let payload = if self.protocol >= 1 {
            self.protocol.to_le_bytes().to_vec()
        } else {
            Vec::new()
        };
        self.write_packet(dev_id, REQUEST_CONTROLLER_DATA, &payload).await?;
        let (_dev, id, data) = timeout(IO_TIMEOUT, self.read_packet())
            .await
            .map_err(|_| CoreError::msg("OpenRGB controller data timeout"))??;
        if id != REQUEST_CONTROLLER_DATA {
            return Err(CoreError::msg(format!(
                "OpenRGB unexpected packet {id} (wanted controller data)"
            )));
        }
        parse_controller(&data, self.protocol)
    }

    async fn set_custom_mode(&mut self, dev_id: u32) -> Result<(), CoreError> {
        if self.custom_mode.contains(&dev_id) {
            return Ok(());
        }
        self.write_packet(dev_id, SETCUSTOMMODE, &[]).await?;
        self.custom_mode.insert(dev_id);
        Ok(())
    }

    async fn update_leds(&mut self, dev_id: u32, colors: &[[u8; 3]]) -> Result<(), CoreError> {
        let payload = pack_update_leds(colors);
        self.write_packet(dev_id, UPDATELEDS, &payload).await
    }

    async fn update_zone_leds(&mut self, dev_id: u32, zone_idx: u32, colors: &[[u8; 3]]) -> Result<(), CoreError> {
        let payload = pack_update_zone_leds(zone_idx, colors);
        self.write_packet(dev_id, UPDATEZONELEDS, &payload).await
    }

    async fn write_packet(&mut self, dev_id: u32, pkt_id: u32, data: &[u8]) -> Result<(), CoreError> {
        let mut buf = Vec::with_capacity(16 + data.len());
        write_header(&mut buf, dev_id, pkt_id, data.len() as u32);
        buf.extend_from_slice(data);
        timeout(IO_TIMEOUT, self.stream.write_all(&buf))
            .await
            .map_err(|_| CoreError::msg("OpenRGB write timeout"))?
            .map_err(|e| CoreError::msg(format!("OpenRGB write: {e}")))?;
        Ok(())
    }

    async fn read_packet(&mut self) -> Result<(u32, u32, Vec<u8>), CoreError> {
        loop {
            let mut hdr = [0u8; 16];
            self.stream
                .read_exact(&mut hdr)
                .await
                .map_err(|e| CoreError::msg(format!("OpenRGB read header: {e}")))?;
            if &hdr[0..4] != MAGIC {
                return Err(CoreError::msg("OpenRGB bad magic"));
            }
            let dev_id = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
            let pkt_id = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            let size = u32::from_le_bytes(hdr[12..16].try_into().unwrap());
            if size > MAX_PACKET {
                return Err(CoreError::msg("OpenRGB packet too large"));
            }
            let mut data = vec![0u8; size as usize];
            if size > 0 {
                self.stream
                    .read_exact(&mut data)
                    .await
                    .map_err(|e| CoreError::msg(format!("OpenRGB read body: {e}")))?;
            }
            // Ignore unsolicited notifications while waiting for a reply.
            if pkt_id == 100 || pkt_id == 10 {
                continue;
            }
            return Ok((dev_id, pkt_id, data));
        }
    }
}

fn bridge(host: &str, connected: bool, error: Option<&str>, n: usize) -> BridgeStatus {
    BridgeStatus {
        id: "openrgb".into(),
        name: "OpenRGB SDK".into(),
        adapter: "openrgb".into(),
        host: host.into(),
        connected,
        implemented: true,
        error: error.map(|s| s.to_string()),
        device_count: n,
    }
}

fn write_header(buf: &mut Vec<u8>, dev_id: u32, pkt_id: u32, size: u32) {
    buf.extend_from_slice(MAGIC);
    buf.extend_from_slice(&dev_id.to_le_bytes());
    buf.extend_from_slice(&pkt_id.to_le_bytes());
    buf.extend_from_slice(&size.to_le_bytes());
}

pub(crate) fn pack_update_leds(colors: &[[u8; 3]]) -> Vec<u8> {
    let n = colors.len() as u16;
    let data_size = 4 + 2 + 4 * colors.len() as u32;
    let mut buf = Vec::with_capacity(data_size as usize);
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.extend_from_slice(&n.to_le_bytes());
    for c in colors {
        buf.push(c[0]);
        buf.push(c[1]);
        buf.push(c[2]);
        buf.push(0);
    }
    buf
}

pub(crate) fn pack_update_zone_leds(zone_idx: u32, colors: &[[u8; 3]]) -> Vec<u8> {
    let n = colors.len() as u16;
    let data_size = 4 + 4 + 2 + 4 * colors.len() as u32;
    let mut buf = Vec::with_capacity(data_size as usize);
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.extend_from_slice(&zone_idx.to_le_bytes());
    buf.extend_from_slice(&n.to_le_bytes());
    for c in colors {
        buf.push(c[0]);
        buf.push(c[1]);
        buf.push(c[2]);
        buf.push(0);
    }
    buf
}

fn zone_colors(effect: &AppliedEffect, color: [u8; 3], led_count: u16) -> Vec<[u8; 3]> {
    gradient_or_fill(effect, color, led_count)
}

fn device_colors(effect: &AppliedEffect, color: [u8; 3], led_count: u16, _zones: &[OpenRgbZoneHandle]) -> Vec<[u8; 3]> {
    gradient_or_fill(effect, color, led_count)
}

fn gradient_or_fill(effect: &AppliedEffect, color: [u8; 3], led_count: u16) -> Vec<[u8; 3]> {
    let n = led_count.max(1) as usize;
    if matches!(effect.kind, EffectKind::Gradient) && n > 1 {
        let end = scale(color, 0.15);
        return (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                [
                    lerp(color[0], end[0], t),
                    lerp(color[1], end[1], t),
                    lerp(color[2], end[2], t),
                ]
            })
            .collect();
    }
    vec![color; n]
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

struct ParsedController {
    typ: i32,
    name: String,
    vendor: String,
    zones: Vec<ParsedZone>,
    led_count: u16,
}

struct ParsedZone {
    name: String,
    leds_count: u32,
}

impl ParsedController {
    fn into_device(self, dev_id: u32) -> DiscoveredDevice {
        let zones: Vec<OpenRgbZoneHandle> = self
            .zones
            .iter()
            .enumerate()
            .map(|(i, z)| OpenRgbZoneHandle {
                id: slug_zone(&z.name, i),
                index: i as u32,
                led_count: z.leds_count.min(u16::MAX as u32) as u16,
            })
            .collect();
        let zone_info: Vec<ZoneInfo> = self
            .zones
            .iter()
            .enumerate()
            .map(|(i, z)| ZoneInfo {
                id: slug_zone(&z.name, i),
                name: z.name.clone(),
                led_count: z.leds_count,
            })
            .collect();
        let virpil = super::virpil::looks_like_openrgb_virpil(&self.name, &self.vendor);
        let kind = if virpil { "hotas".into() } else { device_kind(self.typ) };
        let name = if virpil && !self.name.to_ascii_lowercase().contains("virpil") {
            format!("VIRPIL via OpenRGB · {}", self.name)
        } else {
            self.name
        };
        DiscoveredDevice {
            id: format!("openrgb:{dev_id}"),
            name,
            kind,
            adapter: "openrgb".into(),
            implemented: true,
            connected: true,
            stub_reason: None,
            software_animation: true,
            zones: zone_info,
            handle: DeviceHandle::OpenRgb {
                dev_id,
                led_count: self.led_count,
                zones,
            },
        }
    }
}

fn slug_zone(name: &str, index: usize) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-');
    if s.is_empty() {
        format!("z{index}")
    } else {
        s.to_string()
    }
}

fn device_kind(typ: i32) -> String {
    match typ {
        0 => "motherboard",
        1 => "dram",
        2 => "gpu",
        3 => "cooler",
        4 => "led_strip",
        5 => "keyboard",
        6 => "mouse",
        7 => "mousemat",
        8 => "headset",
        9 => "headset_stand",
        10 => "gamepad",
        11 => "light",
        12 => "speaker",
        13 => "virtual",
        14 => "storage",
        _ => "unknown",
    }
    .into()
}

struct Bin<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bin<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    fn need(&self, n: usize) -> Result<(), CoreError> {
        if self.remaining() < n {
            Err(CoreError::msg("OpenRGB controller data truncated"))
        } else {
            Ok(())
        }
    }
    fn u16(&mut self) -> Result<u16, CoreError> {
        self.need(2)?;
        let v = u16::from_le_bytes(self.data[self.pos..self.pos + 2].try_into().unwrap());
        self.pos += 2;
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32, CoreError> {
        self.need(4)?;
        let v = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }
    fn i32(&mut self) -> Result<i32, CoreError> {
        Ok(self.u32()? as i32)
    }
    fn skip(&mut self, n: usize) -> Result<(), CoreError> {
        self.need(n)?;
        self.pos += n;
        Ok(())
    }
    fn cstr(&mut self) -> Result<String, CoreError> {
        let len = self.u16()? as usize;
        self.need(len)?;
        let raw = &self.data[self.pos..self.pos + len];
        self.pos += len;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        Ok(String::from_utf8_lossy(&raw[..end]).into_owned())
    }
}

fn parse_controller(data: &[u8], protocol: u32) -> Result<ParsedController, CoreError> {
    let mut b = Bin::new(data);
    if b.remaining() < 4 {
        return Err(CoreError::msg("OpenRGB controller data empty"));
    }
    let _data_size = b.u32()?;
    let typ = b.i32()?;
    let name = b.cstr()?;
    let vendor = if protocol >= 1 { b.cstr()? } else { String::new() };
    let _description = b.cstr()?;
    let _version = b.cstr()?;
    let _serial = b.cstr()?;
    let _location = b.cstr()?;
    let num_modes = b.u16()? as usize;
    let _active_mode = b.i32()?;
    for _ in 0..num_modes {
        skip_mode(&mut b, protocol)?;
    }
    let num_zones = b.u16()? as usize;
    let mut zones = Vec::with_capacity(num_zones);
    for _ in 0..num_zones {
        zones.push(parse_zone(&mut b, protocol)?);
    }
    let num_leds = b.u16()?;
    for _ in 0..num_leds {
        let _ = b.cstr()?;
        if protocol < 6 {
            let _ = b.u32()?;
        }
    }
    let num_colors = b.u16()?;
    b.skip(4 * num_colors as usize)?;
    Ok(ParsedController {
        typ,
        name,
        vendor,
        led_count: num_leds.max(num_colors),
        zones,
    })
}

fn skip_mode(b: &mut Bin<'_>, protocol: u32) -> Result<(), CoreError> {
    let _ = b.cstr()?;
    if protocol < 6 {
        let _ = b.i32()?; // mode_value
    }
    let _flags = b.u32()?;
    let _speed_min = b.u32()?;
    let _speed_max = b.u32()?;
    if protocol >= 3 {
        let _bmin = b.u32()?;
        let _bmax = b.u32()?;
    }
    let _cmin = b.u32()?;
    let _cmax = b.u32()?;
    let _speed = b.u32()?;
    if protocol >= 3 {
        let _bri = b.u32()?;
    }
    let _dir = b.u32()?;
    let _color_mode = b.u32()?;
    let n = b.u16()? as usize;
    b.skip(4 * n)?;
    Ok(())
}

fn parse_zone(b: &mut Bin<'_>, protocol: u32) -> Result<ParsedZone, CoreError> {
    let name = b.cstr()?;
    let _typ = b.i32()?;
    let _min = b.u32()?;
    let _max = b.u32()?;
    let leds_count = b.u32()?;
    let matrix_len = b.u16()? as usize;
    b.skip(matrix_len)?;
    if protocol >= 4 {
        let num_seg = b.u16()? as usize;
        for _ in 0..num_seg {
            let _ = b.cstr()?;
            let _ = b.i32()?;
            let _ = b.u32()?;
            let _ = b.u32()?;
        }
    }
    Ok(ParsedZone { name, leds_count })
}

#[cfg(test)]
pub(crate) fn encode_controller_v4(name: &str, typ: i32, zone: &str, leds: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&typ.to_le_bytes());
    push_cstr(&mut body, name);
    push_cstr(&mut body, "TestVendor");
    push_cstr(&mut body, "desc");
    push_cstr(&mut body, "1");
    push_cstr(&mut body, "serial");
    push_cstr(&mut body, "HID");
    body.extend_from_slice(&1u16.to_le_bytes()); // num_modes
    body.extend_from_slice(&0i32.to_le_bytes()); // active_mode
    push_cstr(&mut body, "Direct");
    body.extend_from_slice(&0i32.to_le_bytes()); // mode_value
    for v in [0u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] {
        // flags, speed min/max, bri min/max, colors min/max, speed, bri, dir, color_mode
        body.extend_from_slice(&v.to_le_bytes());
    }
    body.extend_from_slice(&0u16.to_le_bytes()); // mode_num_colors
    body.extend_from_slice(&1u16.to_le_bytes()); // num_zones
    push_cstr(&mut body, zone);
    body.extend_from_slice(&0i32.to_le_bytes()); // type
    body.extend_from_slice(&1u32.to_le_bytes());
    body.extend_from_slice(&(leds as u32).to_le_bytes());
    body.extend_from_slice(&(leds as u32).to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes()); // matrix
    body.extend_from_slice(&0u16.to_le_bytes()); // segments
    body.extend_from_slice(&leds.to_le_bytes());
    for i in 0..leds {
        push_cstr(&mut body, &format!("LED{i}"));
        body.extend_from_slice(&0u32.to_le_bytes());
    }
    body.extend_from_slice(&leds.to_le_bytes());
    for _ in 0..leds {
        body.extend_from_slice(&[0u8, 0, 0, 0]);
    }
    let data_size = (4 + body.len()) as u32;
    let mut out = Vec::with_capacity(data_size as usize);
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend(body);
    out
}

#[cfg(test)]
fn push_cstr(buf: &mut Vec<u8>, s: &str) {
    let mut raw = s.as_bytes().to_vec();
    raw.push(0);
    buf.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    buf.extend_from_slice(&raw);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::net::TcpListener;

    #[test]
    fn parses_v4_fixture() {
        let raw = encode_controller_v4("Test KB", 5, "Main", 6);
        let parsed = parse_controller(&raw, 4).unwrap();
        assert_eq!(parsed.name, "Test KB");
        assert_eq!(parsed.typ, 5);
        assert_eq!(parsed.led_count, 6);
        assert_eq!(parsed.zones.len(), 1);
        assert_eq!(parsed.zones[0].name, "Main");
        assert_eq!(parsed.zones[0].leds_count, 6);
    }

    #[test]
    fn maps_vpc_controller_as_virpil_hotas() {
        let raw = encode_controller_v4("VPC Stick MT-50CM2", 10, "LED", 4);
        let parsed = parse_controller(&raw, 4).unwrap();
        let d = parsed.into_device(2);
        assert_eq!(d.kind, "hotas");
        assert_eq!(d.adapter, "openrgb");
        assert_eq!(d.id, "openrgb:2");
        assert!(d.name.starts_with("VIRPIL via OpenRGB"));
    }

    #[test]
    fn pack_leds_includes_size() {
        let p = pack_update_leds(&[[255, 0, 0], [0, 255, 0]]);
        assert_eq!(&p[0..4], &(14u32).to_le_bytes()); // 4 + 2 + 8
        assert_eq!(&p[4..6], &(2u16).to_le_bytes());
        assert_eq!(&p[6..10], &[255, 0, 0, 0]);
    }

    async fn mock_openrgb(listener: TcpListener, applied: Arc<Mutex<Vec<[u8; 3]>>>) {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let fixture = encode_controller_v4("Mock Keyboard", 5, "Keys", 4);
        loop {
            let mut hdr = [0u8; 16];
            if sock.read_exact(&mut hdr).await.is_err() {
                break;
            }
            let pkt_id = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            let size = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
            let mut body = vec![0u8; size];
            if size > 0 {
                let _ = sock.read_exact(&mut body).await;
            }
            let mut reply = Vec::new();
            match pkt_id {
                REQUEST_PROTOCOL_VERSION => {
                    write_header(&mut reply, 0, REQUEST_PROTOCOL_VERSION, 4);
                    reply.extend_from_slice(&4u32.to_le_bytes());
                }
                SET_CLIENT_NAME | SETCUSTOMMODE => continue,
                REQUEST_CONTROLLER_COUNT => {
                    write_header(&mut reply, 0, REQUEST_CONTROLLER_COUNT, 4);
                    reply.extend_from_slice(&1u32.to_le_bytes());
                }
                REQUEST_CONTROLLER_DATA => {
                    write_header(&mut reply, 0, REQUEST_CONTROLLER_DATA, fixture.len() as u32);
                    reply.extend_from_slice(&fixture);
                }
                UPDATELEDS => {
                    if body.len() >= 10 {
                        applied.lock().unwrap().push([body[6], body[7], body[8]]);
                    }
                    continue;
                }
                _ => continue,
            }
            if sock.write_all(&reply).await.is_err() {
                break;
            }
        }
    }

    #[tokio::test]
    async fn discover_and_apply_against_mock() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let applied = Arc::new(Mutex::new(Vec::new()));
        let applied2 = applied.clone();
        tokio::spawn(async move {
            mock_openrgb(listener, applied2).await;
        });
        let backend = OpenRgbBackend::new();
        backend.configure(&LightingConfig {
            openrgb_host: addr.to_string(),
            openrgb_enabled: true,
            wled_hosts: vec![],
            wled_enabled: false,
        });
        let out = backend.discover().await;
        assert!(out.bridges[0].connected, "{:?}", out.bridges[0].error);
        assert_eq!(out.devices.len(), 1);
        assert_eq!(out.devices[0].kind, "keyboard");
        assert_eq!(out.devices[0].zones[0].name, "Keys");
        let effect = AppliedEffect {
            kind: EffectKind::Static,
            color: "#ff0000".into(),
            brightness: 1.0,
            speed_ms: 700,
        };
        backend
            .apply(&out.devices[0].handle, None, &effect, [255, 0, 0])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let sent = applied.lock().unwrap().clone();
        assert_eq!(sent, vec![[255, 0, 0]]);
    }
}
