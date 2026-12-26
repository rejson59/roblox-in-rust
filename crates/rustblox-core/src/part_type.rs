//! [`PartType`]: the `shape` of a part, i.e. `Enum.PartType`.
//!
//! Roblox stores the shape of a brick in the `shape` property, which is a `token` in XML place
//! files and a `Enum` item in binary ones. Its numeric values are the `Enum.PartType` values,
//! and older files sometimes spell the shape out as text, so both are accepted here.

use crate::value::Value;

/// The shape of a `BasePart`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PartType {
    /// `Ball` — a sphere.
    Ball,
    /// `Block` — the default box.
    #[default]
    Block,
    /// `Cylinder` — a prism with a circular cross-section.
    Cylinder,
    /// `Wedge` — a triangular prism, sloping down towards `+Z`.
    Wedge,
    /// `CornerWedge` — a wedge whose apex is a single corner.
    CornerWedge,
}

impl PartType {
    /// Every shape, in `Enum.PartType` order.
    pub const ALL: [PartType; 5] = [
        PartType::Ball,
        PartType::Block,
        PartType::Cylinder,
        PartType::Wedge,
        PartType::CornerWedge,
    ];

    /// The `Enum.PartType` value, as stored in place files.
    pub fn value(self) -> u32 {
        match self {
            PartType::Ball => 0,
            PartType::Block => 1,
            PartType::Cylinder => 2,
            PartType::Wedge => 3,
            PartType::CornerWedge => 4,
        }
    }

    /// The name Studio shows for the shape.
    pub fn name(self) -> &'static str {
        match self {
            PartType::Ball => "Ball",
            PartType::Block => "Block",
            PartType::Cylinder => "Cylinder",
            PartType::Wedge => "Wedge",
            PartType::CornerWedge => "CornerWedge",
        }
    }

    /// Reads a numeric `Enum.PartType` value.
    pub fn from_value(number: u32) -> Option<PartType> {
        PartType::ALL.iter().copied().find(|shape| shape.value() == number)
    }

    /// Reads a shape name, case-insensitively (`"wedge"`, `"PartType.Wedge"`, ...).
    pub fn from_name(text: &str) -> Option<PartType> {
        let trimmed = text.trim();
        let bare = match trimmed.rsplit_once('.') {
            Some((_, tail)) => tail,
            None => trimmed,
        };
        PartType::ALL
            .iter()
            .copied()
            .find(|shape| shape.name().eq_ignore_ascii_case(bare))
    }

    /// Reads a `shape` property in either of the two encodings place files use.
    pub fn from_value_of(value: &Value) -> Option<PartType> {
        if let Some(number) = value.as_i64() {
            if (0..=u32::MAX as i64).contains(&number) {
                return PartType::from_value(number as u32);
            }
        }
        let text = value.as_str()?;
        let trimmed = text.trim();
        if let Ok(number) = trimmed.parse::<u32>() {
            if let Some(shape) = PartType::from_value(number) {
                return Some(shape);
            }
        }
        PartType::from_name(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_enum_part_type() {
        assert_eq!(PartType::Ball.value(), 0);
        assert_eq!(PartType::Block.value(), 1);
        assert_eq!(PartType::Cylinder.value(), 2);
        assert_eq!(PartType::Wedge.value(), 3);
        assert_eq!(PartType::CornerWedge.value(), 4);
        assert_eq!(PartType::default(), PartType::Block);
    }

    #[test]
    fn names_round_trip() {
        for shape in PartType::ALL {
            assert_eq!(PartType::from_name(shape.name()), Some(shape));
            assert_eq!(PartType::from_name(&shape.name().to_lowercase()), Some(shape));
            assert_eq!(PartType::from_value(shape.value()), Some(shape));
        }
        assert_eq!(PartType::from_name("Enum.PartType.Wedge"), Some(PartType::Wedge));
        assert_eq!(PartType::from_name("Teapot"), None);
    }

    #[test]
    fn reads_tokens_and_text() {
        assert_eq!(PartType::from_value_of(&Value::Enum("3".into())), Some(PartType::Wedge));
        assert_eq!(PartType::from_value_of(&Value::Int(0)), Some(PartType::Ball));
        assert_eq!(PartType::from_value_of(&Value::Enum("CornerWedge".into())), Some(PartType::CornerWedge));
        assert_eq!(PartType::from_value_of(&Value::Float(1.0)), None);
    }
}
