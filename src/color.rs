use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// RGBA color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    #[inline]
    pub fn scale_alpha(self, factor: f32) -> Self {
        let a = ((self.a as f32) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }

    #[inline]
    pub const fn from_bgra_bytes(px: [u8; 4]) -> Self {
        Self {
            r: px[2],
            g: px[1],
            b: px[0],
            a: px[3],
        }
    }

    #[inline]
    pub const fn to_bgra_bytes(self) -> [u8; 4] {
        [self.b, self.g, self.r, self.a]
    }

    #[allow(dead_code)]
    #[inline]
    pub const fn to_bgra_u32(self) -> u32 {
        ((self.a as u32) << 24)
            | ((self.r as u32) << 16)
            | ((self.g as u32) << 8)
            | (self.b as u32)
    }

    /// Win32 COLORREF layout (`0x00BBGGRR`).
    #[inline]
    pub const fn to_colorref(self) -> u32 {
        ((self.b as u32) << 16) | ((self.g as u32) << 8) | (self.r as u32)
    }

    #[inline]
    pub const fn from_colorref(colorref: u32) -> Self {
        Self::rgb(
            (colorref & 0xFF) as u8,
            ((colorref >> 8) & 0xFF) as u8,
            ((colorref >> 16) & 0xFF) as u8,
        )
    }

    pub fn from_hex(s: &str) -> Result<Self, String> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        match hex.len() {
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                let g = u8::from_str_radix(&hex[2..4], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                let b = u8::from_str_radix(&hex[4..6], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                Ok(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                let g = u8::from_str_radix(&hex[2..4], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                let b = u8::from_str_radix(&hex[4..6], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                let a = u8::from_str_radix(&hex[6..8], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?;
                Ok(Self::rgba(r, g, b, a))
            }
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?
                    * 17;
                let g = u8::from_str_radix(&hex[1..2], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?
                    * 17;
                let b = u8::from_str_radix(&hex[2..3], 16)
                    .map_err(|e| format!("invalid hex color '{s}': {e}"))?
                    * 17;
                Ok(Self::rgb(r, g, b))
            }
            _ => Err(format!("expected #RGB, #RRGGBB, or #RRGGBBAA, got '{s}'")),
        }
    }

    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_hex_rgba(self) -> String {
        format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
    }

    pub fn to_css_rgb(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn to_css_hsl(self) -> String {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;

        let (h, s) = if d.abs() < 1e-6 {
            (0.0, 0.0)
        } else {
            let s = d / (1.0 - (2.0 * l - 1.0).abs());
            let mut h = if (max - r).abs() < 1e-6 {
                ((g - b) / d) + if g < b { 6.0 } else { 0.0 }
            } else if (max - g).abs() < 1e-6 {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
            h *= 60.0;
            (h, s)
        };

        format!(
            "hsl({}, {}%, {}%)",
            h.round() as i32,
            (s * 100.0).round() as i32,
            (l * 100.0).round() as i32
        )
    }

    /// Fast integer Porter-Duff source-over blend onto an opaque/semi-opaque BGRA pixel.
    #[inline]
    pub fn blend_bgra_in_place(dst: &mut [u8; 4], src: Self) {
        let sa = src.a as u32;
        if sa == 0 {
            return;
        }
        if sa == 255 {
            *dst = src.to_bgra_bytes();
            return;
        }
        let inv = 255 - sa;
        dst[0] = ((src.b as u32 * sa + dst[0] as u32 * inv + 127) / 255) as u8;
        dst[1] = ((src.g as u32 * sa + dst[1] as u32 * inv + 127) / 255) as u8;
        dst[2] = ((src.r as u32 * sa + dst[2] as u32 * inv + 127) / 255) as u8;
        dst[3] = (sa + ((dst[3] as u32 * inv + 127) / 255)).min(255) as u8;
    }

    #[allow(dead_code)]
    #[inline]
    pub fn lerp(a: Self, b: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (a.r as f32 * inv + b.r as f32 * t).round() as u8,
            g: (a.g as f32 * inv + b.g as f32 * t).round() as u8,
            b: (a.b as f32 * inv + b.b as f32 * t).round() as u8,
            a: (a.a as f32 * inv + b.a as f32 * t).round() as u8,
        }
    }

    /// Perceived relative luminance in [0.0, 1.0].
    #[inline]
    pub fn luminance(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }

    #[inline]
    pub fn contrasting_fg(self) -> Self {
        if self.luminance() > 0.56 {
            Self::rgb(20, 24, 32)
        } else {
            Self::rgb(245, 247, 250)
        }
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.a == 255 {
            serializer.serialize_str(&self.to_hex_rgb())
        } else {
            serializer.serialize_str(&self.to_hex_rgba())
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ColorVisitor;

        impl<'de> de::Visitor<'de> for ColorVisitor {
            type Value = Color;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "a hex color string like #RRGGBB or [r, g, b, a]")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Color::from_hex(v).map_err(de::Error::custom)
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let r: u8 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let g: u8 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                let b: u8 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(2, &self))?;
                let a: u8 = seq.next_element()?.unwrap_or(255);
                Ok(Color::rgba(r, g, b, a))
            }
        }

        deserializer.deserialize_any(ColorVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_and_formats() {
        let c = Color::from_hex("#FF3B30").unwrap();
        assert_eq!(c, Color::rgb(255, 59, 48));
        assert_eq!(c.to_hex_rgb(), "#FF3B30");
        assert_eq!(c.to_css_rgb(), "rgb(255, 59, 48)");
        assert_eq!(c.to_css_hsl(), "hsl(3, 100%, 59%)");

        let c_alpha = Color::from_hex("#11223380").unwrap();
        assert_eq!(c_alpha, Color::rgba(0x11, 0x22, 0x33, 0x80));
        assert_eq!(c_alpha.to_hex_rgba(), "#11223380");

        let short = Color::from_hex("#f0a").unwrap();
        assert_eq!(short, Color::rgb(255, 0, 170));
    }

    #[test]
    fn serde_round_trip() {
        let colors = vec![Color::rgb(10, 20, 30), Color::rgba(40, 50, 60, 128)];
        let json = serde_json::to_string(&colors).unwrap();
        assert_eq!(json, r##"["#0A141E","#28323C80"]"##);
        let parsed: Vec<Color> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, colors);

        let arr_parsed: Color = serde_json::from_str("[100, 150, 200, 220]").unwrap();
        assert_eq!(arr_parsed, Color::rgba(100, 150, 200, 220));
    }

    #[test]
    fn alpha_blending_and_colorref() {
        let mut dst = [0u8, 0, 0, 255];
        Color::blend_bgra_in_place(&mut dst, Color::rgba(200, 100, 50, 128));
        assert!(dst[2] >= 99 && dst[2] <= 101);
        assert!(dst[1] >= 49 && dst[1] <= 51);
        assert!(dst[0] >= 24 && dst[0] <= 26);

        let orig = Color::rgb(18, 52, 86);
        assert_eq!(Color::from_colorref(orig.to_colorref()), orig);
    }
}
