//! `Vector2` and `Vector3`, matching the semantics of their Luau counterparts.

use crate::error::Result;
use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A 2D vector. Roblox uses it for GUI offsets, `UDim2` and texture sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector2 {
    /// Horizontal component.
    pub x: f32,
    /// Vertical component.
    pub y: f32,
}

impl Vector2 {
    /// `(0, 0)`.
    pub const ZERO: Vector2 = Vector2 { x: 0.0, y: 0.0 };

    /// Builds a vector from its components.
    pub fn new(x: f32, y: f32) -> Self {
        Vector2 { x, y }
    }

    /// A vector with both components set to `value`.
    pub fn splat(value: f32) -> Self {
        Vector2 { x: value, y: value }
    }

    /// Dot product.
    pub fn dot(self, other: Vector2) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// Euclidean length.
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// Unit vector in the same direction; the zero vector stays zero (like Roblox).
    pub fn unit(self) -> Self {
        let length = self.length();
        if length <= f32::EPSILON {
            Vector2::ZERO
        } else {
            self / length
        }
    }

    /// Component-wise minimum.
    pub fn min(self, other: Vector2) -> Self {
        Vector2 { x: self.x.min(other.x), y: self.y.min(other.y) }
    }

    /// Component-wise maximum.
    pub fn max(self, other: Vector2) -> Self {
        Vector2 { x: self.x.max(other.x), y: self.y.max(other.y) }
    }

    /// Absolute value of every component.
    pub fn abs(self) -> Self {
        Vector2 { x: self.x.abs(), y: self.y.abs() }
    }

    /// Linear interpolation from `self` towards `other`.
    pub fn lerp(self, other: Vector2, alpha: f32) -> Self {
        self + (other - self) * alpha
    }

    /// The components as an array.
    pub fn to_array(self) -> [f32; 2] {
        [self.x, self.y]
    }

    /// Reads a vector back from an array.
    pub fn from_array(values: [f32; 2]) -> Self {
        Vector2 { x: values[0], y: values[1] }
    }

    /// Parses `"1, 2"`, `"(1, 2)"` or `"{1, 2}"`.
    pub fn parse(text: &str) -> Result<Self> {
        let parts = parse_components(text)?;
        if parts.len() != 2 {
            return Err(crate::err!("expected 2 components in {:?}, got {}", text, parts.len()));
        }
        Ok(Vector2 { x: parts[0], y: parts[1] })
    }
}

impl fmt::Display for Vector2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}", self.x, self.y)
    }
}

impl Add for Vector2 {
    type Output = Vector2;
    fn add(self, other: Vector2) -> Vector2 {
        Vector2 { x: self.x + other.x, y: self.y + other.y }
    }
}

impl Sub for Vector2 {
    type Output = Vector2;
    fn sub(self, other: Vector2) -> Vector2 {
        Vector2 { x: self.x - other.x, y: self.y - other.y }
    }
}

impl Mul<f32> for Vector2 {
    type Output = Vector2;
    fn mul(self, scalar: f32) -> Vector2 {
        Vector2 { x: self.x * scalar, y: self.y * scalar }
    }
}

impl Div<f32> for Vector2 {
    type Output = Vector2;
    fn div(self, scalar: f32) -> Vector2 {
        Vector2 { x: self.x / scalar, y: self.y / scalar }
    }
}

impl Neg for Vector2 {
    type Output = Vector2;
    fn neg(self) -> Vector2 {
        Vector2 { x: -self.x, y: -self.y }
    }
}

impl AddAssign for Vector2 {
    fn add_assign(&mut self, other: Vector2) {
        self.x += other.x;
        self.y += other.y;
    }
}

impl SubAssign for Vector2 {
    fn sub_assign(&mut self, other: Vector2) {
        self.x -= other.x;
        self.y -= other.y;
    }
}

/// A 3D vector: positions, sizes, directions, normals.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    /// X component (right in Roblox's world space).
    pub x: f32,
    /// Y component (up).
    pub y: f32,
    /// Z component (backwards; the camera looks down -Z).
    pub z: f32,
}

impl Vector3 {
    /// `(0, 0, 0)`.
    pub const ZERO: Vector3 = Vector3 { x: 0.0, y: 0.0, z: 0.0 };
    /// `(1, 1, 1)`.
    pub const ONE: Vector3 = Vector3 { x: 1.0, y: 1.0, z: 1.0 };
    /// `(1, 0, 0)`.
    pub const X: Vector3 = Vector3 { x: 1.0, y: 0.0, z: 0.0 };
    /// `(0, 1, 0)`.
    pub const Y: Vector3 = Vector3 { x: 0.0, y: 1.0, z: 0.0 };
    /// `(0, 0, 1)`.
    pub const Z: Vector3 = Vector3 { x: 0.0, y: 0.0, z: 1.0 };

    /// Builds a vector from its components.
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vector3 { x, y, z }
    }

    /// A vector with all components set to `value`.
    pub fn splat(value: f32) -> Self {
        Vector3 { x: value, y: value, z: value }
    }

    /// Dot product.
    pub fn dot(self, other: Vector3) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Cross product (`self x other`), right-handed.
    pub fn cross(self, other: Vector3) -> Vector3 {
        Vector3 {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// Euclidean length.
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// Squared length; cheaper than [`Vector3::length`] for comparisons.
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    /// Unit vector in the same direction; the zero vector stays zero (like Roblox).
    pub fn unit(self) -> Self {
        let length = self.length();
        if length <= 1e-20 {
            Vector3::ZERO
        } else {
            self / length
        }
    }

    /// Component-wise minimum.
    pub fn min(self, other: Vector3) -> Self {
        Vector3 { x: self.x.min(other.x), y: self.y.min(other.y), z: self.z.min(other.z) }
    }

    /// Component-wise maximum.
    pub fn max(self, other: Vector3) -> Self {
        Vector3 { x: self.x.max(other.x), y: self.y.max(other.y), z: self.z.max(other.z) }
    }

    /// Absolute value of every component.
    pub fn abs(self) -> Self {
        Vector3 { x: self.x.abs(), y: self.y.abs(), z: self.z.abs() }
    }

    /// Linear interpolation from `self` towards `other`.
    pub fn lerp(self, other: Vector3, alpha: f32) -> Self {
        self + (other - self) * alpha
    }

    /// The components as an array.
    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// Reads a vector back from an array.
    pub fn from_array(values: [f32; 3]) -> Self {
        Vector3 { x: values[0], y: values[1], z: values[2] }
    }

    /// The largest component.
    pub fn max_component(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }

    /// Parses `"1, 2, 3"`, `"(1, 2, 3)"` or `"{1, 2, 3}"`.
    pub fn parse(text: &str) -> Result<Self> {
        let parts = parse_components(text)?;
        if parts.len() != 3 {
            return Err(crate::err!("expected 3 components in {:?}, got {}", text, parts.len()));
        }
        Ok(Vector3 { x: parts[0], y: parts[1], z: parts[2] })
    }
}

impl fmt::Display for Vector3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}, {}", self.x, self.y, self.z)
    }
}

impl Add for Vector3 {
    type Output = Vector3;
    fn add(self, other: Vector3) -> Vector3 {
        Vector3 { x: self.x + other.x, y: self.y + other.y, z: self.z + other.z }
    }
}

impl Sub for Vector3 {
    type Output = Vector3;
    fn sub(self, other: Vector3) -> Vector3 {
        Vector3 { x: self.x - other.x, y: self.y - other.y, z: self.z - other.z }
    }
}

impl Mul<f32> for Vector3 {
    type Output = Vector3;
    fn mul(self, scalar: f32) -> Vector3 {
        Vector3 { x: self.x * scalar, y: self.y * scalar, z: self.z * scalar }
    }
}

impl Mul<Vector3> for f32 {
    type Output = Vector3;
    fn mul(self, vector: Vector3) -> Vector3 {
        vector * self
    }
}

impl Div<f32> for Vector3 {
    type Output = Vector3;
    fn div(self, scalar: f32) -> Vector3 {
        Vector3 { x: self.x / scalar, y: self.y / scalar, z: self.z / scalar }
    }
}

impl Neg for Vector3 {
    type Output = Vector3;
    fn neg(self) -> Vector3 {
        Vector3 { x: -self.x, y: -self.y, z: -self.z }
    }
}

impl AddAssign for Vector3 {
    fn add_assign(&mut self, other: Vector3) {
        self.x += other.x;
        self.y += other.y;
        self.z += other.z;
    }
}

impl SubAssign for Vector3 {
    fn sub_assign(&mut self, other: Vector3) {
        self.x -= other.x;
        self.y -= other.y;
        self.z -= other.z;
    }
}

/// Splits `"(1, 2, 3)"` / `"1, 2"` into numbers. Used by [`Vector2::parse`] and
/// [`Vector3::parse`], and by the CLI for `--camera x,y,z`.
pub fn parse_components(text: &str) -> Result<Vec<f32>> {
    let trimmed = text.trim().trim_matches(|c| c == '(' || c == ')' || c == '{' || c == '}');
    if trimmed.is_empty() {
        return Err(crate::err!("expected numbers, got an empty string"));
    }
    let mut values = Vec::new();
    for part in trimmed.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(crate::err!("empty component in {:?}", text));
        }
        let value: f32 = part.parse()?;
        values.push(value);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector3_basics() {
        let a = Vector3::new(1.0, 2.0, 3.0);
        let b = Vector3::new(4.0, 5.0, 6.0);
        assert_eq!(a + b, Vector3::new(5.0, 7.0, 9.0));
        assert_eq!(a.dot(b), 32.0);
        assert_eq!(a.cross(b), Vector3::new(-3.0, 6.0, -3.0));
        assert!((Vector3::new(3.0, 4.0, 0.0).length() - 5.0).abs() < 1e-6);
    }

    #[test]
    fn unit_of_zero_is_zero() {
        assert_eq!(Vector3::ZERO.unit(), Vector3::ZERO);
    }

    #[test]
    fn cross_is_right_handed() {
        // In Roblox's right-handed world, X cross Y = Z.
        assert_eq!(Vector3::X.cross(Vector3::Y), Vector3::Z);
    }

    #[test]
    fn parse_accepts_roblox_print_format() {
        assert_eq!(Vector3::parse("1, 2, 3").unwrap(), Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(Vector3::parse("{1, 2, 3}").unwrap(), Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(Vector2::parse("(4, 5)").unwrap(), Vector2::new(4.0, 5.0));
        assert!(Vector3::parse("1, 2").is_err());
    }

    #[test]
    fn scalar_multiplies_vector_from_the_left() {
        assert_eq!(2.0 * Vector3::new(1.0, 1.0, 1.0), Vector3::new(2.0, 2.0, 2.0));
    }
}
