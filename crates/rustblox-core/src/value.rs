//! [`Value`]: a single, loosely typed property value.
//!
//! A place file stores properties as `(name, type, value)` triples. Rather than a type per
//! property (there are hundreds), RustBlox keeps a small enum of the shapes that actually
//! appear in `.rbxlx`/`.rbxl` files and converts lazily through the `as_*` accessors.

use crate::cframe::CFrame;
use crate::color::{BrickColor, Color3};
use crate::vector::{Vector2, Vector3};
use std::fmt;

/// One property value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `string` properties (`Part.Name`).
    String(String),
    /// `bool` properties (`Part.Anchored`).
    Bool(bool),
    /// `int` properties (`Part.BrickColor`) as well as `int64`.
    Int(i64),
    /// `float`/`double` properties (`Part.Transparency`).
    Float(f64),
    /// `Vector2` properties.
    Vector2(Vector2),
    /// `Vector3` properties (`Part.Size`).
    Vector3(Vector3),
    /// `CoordinateFrame` properties (`Part.CFrame`).
    CFrame(CFrame),
    /// `Color3` properties (`Part.Color`).
    Color3(Color3),
    /// `BrickColor` properties (legacy palette index).
    BrickColor(BrickColor),
    /// `token`/`Enum` properties, e.g. `Enum.Material.Plastic`.
    Enum(String),
    /// `Content` properties (`Part.TextureID`).
    Content(String),
    /// A reference to another instance, in `.rbxlx` a `referent` id.
    Referent(String),
    /// Anything RustBlox does not model yet (sequences, numbersequences, rotations, ...),
    /// kept as text so nothing is silently lost.
    Raw(String),
}

impl Value {
    /// The name of the value type, as it would appear in a place file.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::String(_) => "string",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Vector2(_) => "Vector2",
            Value::Vector3(_) => "Vector3",
            Value::CFrame(_) => "CoordinateFrame",
            Value::Color3(_) => "Color3",
            Value::BrickColor(_) => "BrickColor",
            Value::Enum(_) => "token",
            Value::Content(_) => "Content",
            Value::Referent(_) => "Ref",
            Value::Raw(_) => "raw",
        }
    }

    /// The text of a string-like value.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text)
            | Value::Content(text)
            | Value::Enum(text)
            | Value::Referent(text)
            | Value::Raw(text) => Some(text),
            _ => None,
        }
    }

    /// The value as an `f64`, accepting integers and floats.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(value) => Some(*value),
            Value::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    /// The value as an `f32`.
    pub fn as_f32(&self) -> Option<f32> {
        self.as_f64().map(|value| value as f32)
    }

    /// The value as an `i64`, accepting floats that happen to be whole numbers.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(value) => Some(*value),
            Value::Float(value) => Some(*value as i64),
            _ => None,
        }
    }

    /// The value as a `bool`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as a [`Vector3`].
    pub fn as_vector3(&self) -> Option<Vector3> {
        match self {
            Value::Vector3(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as a [`Vector2`].
    pub fn as_vector2(&self) -> Option<Vector2> {
        match self {
            Value::Vector2(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as a [`CFrame`].
    pub fn as_cframe(&self) -> Option<CFrame> {
        match self {
            Value::CFrame(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as a [`Color3`], resolving `BrickColor` through the palette.
    pub fn as_color3(&self) -> Option<Color3> {
        match self {
            Value::Color3(value) => Some(*value),
            Value::BrickColor(value) => Some(value.color3()),
            _ => None,
        }
    }

    /// A one-line rendering of the value, used by the CLI.
    pub fn render(&self) -> String {
        match self {
            Value::String(text) => format!("{:?}", text),
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::Float(value) => format!("{}", value),
            Value::Vector2(value) => format!("Vector2({})", value),
            Value::Vector3(value) => format!("Vector3({})", value),
            Value::CFrame(value) => format!("{}", value),
            Value::Color3(value) => format!("Color3({}) #{}", value, value.to_hex()),
            Value::BrickColor(value) => format!("BrickColor({})", value),
            Value::Enum(text) => text.clone(),
            Value::Content(text) => format!("rbxassetid://{}", text),
            Value::Referent(text) => format!("referenced {}", text),
            Value::Raw(text) => text.clone(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::String(value.to_string())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Value::String(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Value::Int(value as i64)
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Value::Int(value)
    }
}

impl From<u16> for Value {
    fn from(value: u16) -> Self {
        Value::Int(value as i64)
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Value::Float(value as f64)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Value::Float(value)
    }
}

impl From<Vector2> for Value {
    fn from(value: Vector2) -> Self {
        Value::Vector2(value)
    }
}

impl From<Vector3> for Value {
    fn from(value: Vector3) -> Self {
        Value::Vector3(value)
    }
}

impl From<CFrame> for Value {
    fn from(value: CFrame) -> Self {
        Value::CFrame(value)
    }
}

impl From<Color3> for Value {
    fn from(value: Color3) -> Self {
        Value::Color3(value)
    }
}

impl From<BrickColor> for Value {
    fn from(value: BrickColor) -> Self {
        Value::BrickColor(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_accessors_cross_types() {
        assert_eq!(Value::Int(4).as_f32(), Some(4.0));
        assert_eq!(Value::Float(4.5).as_i64(), Some(4));
        assert_eq!(Value::Float(4.5).as_bool(), None);
    }

    #[test]
    fn brick_colour_resolves_through_palette() {
        let value = Value::from(BrickColor::new(194));
        assert_eq!(value.as_color3(), Some(Color3::from_rgb(163, 162, 165)));
    }

    #[test]
    fn render_is_human_readable() {
        assert_eq!(Value::from(3.0_f32).render(), "3");
        assert_eq!(Value::from(Vector3::new(1.0, 2.0, 3.0)).render(), "Vector3(1, 2, 3)");
    }
}
