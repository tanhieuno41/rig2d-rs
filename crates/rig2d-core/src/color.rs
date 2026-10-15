//! Colour handling. Spine JSON stores colours as 8-digit "rrggbbaa" hex strings.

/// Parse `"rrggbbaa"` / `"rrggbb"` / `"#rrggbbaa"` into linear `[r, g, b, a]` in 0..=1.
/// Anything unparseable falls back to opaque white, matching the reference engine.
pub fn parse_color(value: Option<&str>) -> [f64; 4] {
    match value {
        None => [1.0, 1.0, 1.0, 1.0],
        Some(raw) => {
            let h = raw.trim_start_matches('#');
            if h.len() < 6 {
                return [1.0, 1.0, 1.0, 1.0];
            }
            let byte = |i: usize| -> f64 {
                u8::from_str_radix(&h[i..i + 2], 16).map(|v| v as f64 / 255.0).unwrap_or(1.0)
            };
            [byte(0), byte(2), byte(4), if h.len() >= 8 { byte(6) } else { 1.0 }]
        }
    }
}

/// Serialise back to the 8-digit hex form the format uses.
pub fn format_color(c: [f64; 4]) -> String {
    let mut out = String::with_capacity(8);
    for v in c {
        let byte = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Component-wise interpolation, used by colour timelines.
pub fn lerp_color(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let c = parse_color(Some("ff880080"));
        assert!((c[0] - 1.0).abs() < 1e-9);
        assert!((c[1] - 136.0 / 255.0).abs() < 1e-9);
        assert!((c[3] - 128.0 / 255.0).abs() < 1e-9);
        assert_eq!(format_color(c), "ff880080");
        assert_eq!(parse_color(None), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(format_color(parse_color(Some("#00ff00"))), "00ff00ff");
    }

    #[test]
    fn interpolation_midpoint() {
        let mid = lerp_color(parse_color(Some("ffffffff")), parse_color(Some("ff0000ff")), 0.5);
        assert_eq!(format_color(mid), "ff8080ff");
    }
}
