//! Colours: the floating point [`Color3`] and the legacy [`BrickColor`] palette.
//!
//! `Color3` is what modern properties (`Part.Color`, `UI element.BackgroundColor3`) store:
//! three `f32`s in `0.0..=1.0`. `BrickColor` is the older, integer-indexed Studio palette that
//! parts still carry for compatibility; it is translated to a `Color3` here so the renderer
//! never has to care which one a place file used.

use std::fmt;

/// A linear RGB colour with components in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color3 {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
}

impl Default for Color3 {
    fn default() -> Self {
        Color3 { r: 0.0, g: 0.0, b: 0.0 }
    }
}

impl Color3 {
    /// Builds a colour from three `f32` components.
    pub fn new(r: f32, g: f32, b: f32) -> Self {
        Color3 { r, g, b }
    }

    /// Builds a colour from 8-bit channels.
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Color3 { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0 }
    }

    /// A grey of the given brightness.
    pub fn grey(value: f32) -> Self {
        Color3 { r: value, g: value, b: value }
    }

    /// Parses `"#RRGGBB"`, `"RRGGBB"`, `"#RGB"` or `"#RRGGBBAA"` (alpha is ignored).
    pub fn from_hex(text: &str) -> Option<Self> {
        let hex = text.trim().trim_start_matches('#');
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|value| value as u8))
            .collect::<Option<Vec<u8>>>()?;
        match digits.len() {
            3 => Some(Color3::from_rgb(digits[0] * 17, digits[1] * 17, digits[2] * 17)),
            6 | 8 => Some(Color3::from_rgb(
                digits[0] * 16 + digits[1],
                digits[2] * 16 + digits[3],
                digits[4] * 16 + digits[5],
            )),
            _ => None,
        }
    }

    /// The colour as 8-bit channels, with every component clamped into range.
    pub fn to_rgb_u8(self) -> (u8, u8, u8) {
        let clamp = |value: f32| -> u8 {
            (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
        };
        (clamp(self.r), clamp(self.g), clamp(self.b))
    }

    /// The colour as `"RRGGBB"`.
    pub fn to_hex(self) -> String {
        let (r, g, b) = self.to_rgb_u8();
        format!("{:02X}{:02X}{:02X}", r, g, b)
    }

    /// Perceived brightness, using the same weights Roblox's `Color3` maths uses loosely.
    pub fn brightness(self) -> f32 {
        0.299 * self.r + 0.587 * self.g + 0.114 * self.b
    }

    /// Linear interpolation towards `other`.
    pub fn lerp(self, other: Color3, alpha: f32) -> Self {
        Color3 {
            r: self.r + (other.r - self.r) * alpha,
            g: self.g + (other.g - self.g) * alpha,
            b: self.b + (other.b - self.b) * alpha,
        }
    }

    /// Component-wise product, used for tinting and for shading.
    pub fn multiply(self, other: Color3) -> Self {
        Color3 { r: self.r * other.r, g: self.g * other.g, b: self.b * other.b }
    }

    /// Scales the colour by a single factor (lighting).
    pub fn scale(self, factor: f32) -> Self {
        Color3 { r: self.r * factor, g: self.g * factor, b: self.b * factor }
    }

    /// Clamps every component into `0.0..=1.0`.
    pub fn clamp(self) -> Self {
        Color3 {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
        }
    }
}

impl fmt::Display for Color3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (r, g, b) = self.to_rgb_u8();
        write!(f, "#{:02X}{:02X}{:02X}", r, g, b)
    }
}

/// The legacy Studio palette entry a part points at, e.g. `194` for "Medium stone grey".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct BrickColor {
    number: u16,
}

/// Studio palette entries RustBlox knows by heart.
///
/// The RGB values are the palette's published colours rounded to 8 bits. The list is
/// intentionally short — it covers what baseplates and the templates use — and unknown
/// numbers fall back to [`BrickColor::FALLBACK_GREY`] instead of failing.
const PALETTE: &[(u16, u8, u8, u8, &str)] = &[
    (1, 242, 243, 243, "White"),
    (2, 161, 165, 162, "Grey"),
    (5, 215, 197, 154, "Brick yellow"),
    (18, 204, 142, 105, "Nougat"),
    (21, 196, 40, 28, "Bright red"),
    (23, 13, 105, 172, "Bright blue"),
    (24, 245, 205, 48, "Bright yellow"),
    (26, 27, 42, 53, "Black"),
    (28, 40, 127, 71, "Dark green"),
    (29, 161, 196, 140, "Medium green"),
    (37, 75, 151, 75, "Bright green"),
    (38, 160, 95, 53, "Dark orange"),
    (45, 180, 210, 228, "Light blue"),
    (100, 238, 196, 182, "Light reddish brown"),
    (101, 218, 133, 121, "Medium red"),
    (102, 110, 153, 202, "Medium blue"),
    (104, 107, 50, 124, "Bright violet"),
    (105, 226, 244, 61, "Br. yellowish green"),
    (106, 218, 133, 65, "Bright orange"),
    (107, 0, 143, 156, "Bright bluish green"),
    (119, 164, 189, 71, "Br. yellowish green"),
    (125, 234, 184, 146, "Light orange"),
    (135, 116, 134, 157, "Sand blue"),
    (141, 39, 70, 45, "Earth green"),
    (192, 105, 64, 40, "Reddish brown"),
    (194, 163, 162, 165, "Medium stone grey"),
    (199, 99, 95, 98, "Dark stone grey"),
    (208, 229, 228, 223, "Light stone grey"),
    (217, 124, 92, 70, "Brown"),
    (1003, 16, 18, 24, "Really black"),
    (1026, 255, 0, 0, "Really red"),
];

impl BrickColor {
    /// The grey returned for numbers missing from [`PALETTE`].
    pub const FALLBACK_GREY: (u8, u8, u8) = (163, 162, 165);

    /// Wraps a palette number.
    pub fn new(number: u16) -> Self {
        BrickColor { number }
    }

    /// The palette number, e.g. `194`.
    pub fn number(self) -> u16 {
        self.number
    }

    /// The palette entry, if RustBlox knows it.
    pub fn entry(self) -> Option<&'static (u16, u8, u8, u8, &'static str)> {
        PALETTE.iter().find(|entry| entry.0 == self.number)
    }

    /// The palette name, e.g. `"Medium stone grey"`.
    pub fn name(self) -> &'static str {
        match self.entry() {
            Some(entry) => entry.4,
            None => "Unknown",
        }
    }

    /// The colour Studio would draw for this palette number.
    pub fn color3(self) -> Color3 {
        match self.entry() {
            Some(entry) => Color3::from_rgb(entry.1, entry.2, entry.3),
            None => {
                let (r, g, b) = BrickColor::FALLBACK_GREY;
                Color3::from_rgb(r, g, b)
            }
        }
    }

    /// Looks a palette entry up by name, case-insensitively (`"Bright red"`).
    pub fn from_name(name: &str) -> Option<Self> {
        let needle = name.trim().to_ascii_lowercase();
        PALETTE
            .iter()
            .find(|entry| entry.4.to_ascii_lowercase() == needle)
            .map(|entry| BrickColor { number: entry.0 })
    }

    /// The number of palette entries RustBlox ships with.
    pub fn known_count() -> usize {
        PALETTE.len()
    }

    /// All known entries as `(number, name)` pairs, for `rustblox colors`.
    pub fn all() -> Vec<(u16, &'static str)> {
        PALETTE.iter().map(|entry| (entry.0, entry.4)).collect()
    }
}

impl fmt::Display for BrickColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name(), self.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_round_trip() {
        let colour = Color3::from_rgb(12, 200, 55);
        assert_eq!(colour.to_rgb_u8(), (12, 200, 55));
        assert_eq!(colour.to_hex(), "0CC837");
    }

    #[test]
    fn hex_parsing_handles_short_and_long_forms() {
        assert_eq!(Color3::from_hex("#ffffff").unwrap(), Color3::new(1.0, 1.0, 1.0));
        assert_eq!(Color3::from_hex("f00").unwrap(), Color3::new(1.0, 0.0, 0.0));
        assert_eq!(Color3::from_hex("#0CC837FF").unwrap().to_hex(), "0CC837");
        assert!(Color3::from_hex("nope").is_none());
    }

    #[test]
    fn clamping_protects_the_encoder() {
        let wild = Color3::new(4.0, -2.0, 0.5);
        assert_eq!(wild.to_rgb_u8(), (255, 0, 128));
    }

    #[test]
    fn brick_colour_palette_lookup() {
        let grey = BrickColor::new(194);
        assert_eq!(grey.name(), "Medium stone grey");
        assert_eq!(grey.color3(), Color3::from_rgb(163, 162, 165));
        assert_eq!(BrickColor::from_name("bright red"), Some(BrickColor::new(21)));
        assert_eq!(BrickColor::new(9999).name(), "Unknown");
    }
}
