use super::{AppliedEffect, EffectKind};

pub fn parse_hex(color: &str) -> [u8; 3] {
    let s = color.trim().trim_start_matches('#');
    if s.len() == 3 {
        return [
            nibble(s.as_bytes()[0]),
            nibble(s.as_bytes()[1]),
            nibble(s.as_bytes()[2]),
        ];
    }
    if s.len() >= 6 {
        return [byte(&s[0..2]), byte(&s[2..4]), byte(&s[4..6])];
    }
    [0, 0, 0]
}

fn nibble(c: u8) -> u8 {
    let v = match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    };
    v * 17
}

fn byte(s: &str) -> u8 {
    u8::from_str_radix(s, 16).unwrap_or(0)
}

pub fn scale(color: [u8; 3], brightness: f32) -> [u8; 3] {
    let b = brightness.clamp(0.0, 1.0);
    [
        (color[0] as f32 * b).round() as u8,
        (color[1] as f32 * b).round() as u8,
        (color[2] as f32 * b).round() as u8,
    ]
}

/// Hardware RGB after brightness. When `software` is true, pulse/blink are baked into the RGB
/// so adapters that only accept static LED colors still animate.
pub fn frame_rgb(effect: &AppliedEffect, t_ms: u64, software: bool) -> [u8; 3] {
    if matches!(effect.kind, EffectKind::Off) {
        return [0, 0, 0];
    }
    let base = parse_hex(&effect.color);
    let brightness = effect.brightness.clamp(0.0, 1.0);
    if !software {
        return scale(base, brightness);
    }
    match effect.kind {
        EffectKind::Pulse => {
            let period = effect.speed_ms.max(1) as u64;
            let phase = (t_ms % period) as f32 / period as f32;
            let wave = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
            scale(base, brightness * (0.22 + 0.78 * wave))
        }
        EffectKind::Blink => {
            let period = effect.speed_ms.max(1) as u64;
            if (t_ms % period) < period / 2 {
                scale(base, brightness)
            } else {
                [0, 0, 0]
            }
        }
        EffectKind::Gradient | EffectKind::Static | EffectKind::Off => scale(base, brightness),
    }
}

pub fn wled_fx(kind: EffectKind) -> u8 {
    match kind {
        EffectKind::Static | EffectKind::Off | EffectKind::Gradient => 0,
        EffectKind::Blink => 1,
        EffectKind::Pulse => 2,
    }
}

pub fn wled_speed(speed_ms: u32) -> u8 {
    // WLED sx 0–255; map a 200–2000 ms period onto that range (faster = higher).
    let ms = speed_ms.clamp(80, 4000);
    let t = (2000.0 / ms as f32).clamp(0.05, 8.0);
    (t * 32.0).clamp(1.0, 255.0) as u8
}

pub fn brightness_u8(brightness: f32) -> u8 {
    (brightness.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex() {
        assert_eq!(parse_hex("#ff2a2a"), [255, 42, 42]);
        assert_eq!(parse_hex("0f0"), [0, 255, 0]);
        assert_eq!(parse_hex("#22d3ee"), [0x22, 0xd3, 0xee]);
    }

    #[test]
    fn off_is_black() {
        let e = AppliedEffect {
            kind: EffectKind::Off,
            color: "#ffffff".into(),
            brightness: 1.0,
            speed_ms: 500,
        };
        assert_eq!(frame_rgb(&e, 0, true), [0, 0, 0]);
        assert_eq!(frame_rgb(&e, 0, false), [0, 0, 0]);
    }

    #[test]
    fn blink_software_goes_dark() {
        let e = AppliedEffect {
            kind: EffectKind::Blink,
            color: "#ffffff".into(),
            brightness: 1.0,
            speed_ms: 100,
        };
        assert_eq!(frame_rgb(&e, 10, true), [255, 255, 255]);
        assert_eq!(frame_rgb(&e, 60, true), [0, 0, 0]);
    }
}
