//! `CFrame`: Roblox's coordinate frame, a rotation followed by a translation.
//!
//! A `CFrame` transforms a point from object space to world space as `R * p + t`. Composing
//! two frames with `*` (as in Luau's `cframeA * cframeB`) applies `cframeB` first, which is
//! why the composition multiplies the rotations and transforms the second position:
//! `(A * B).position = A.transform_point(B.position)`.

use crate::error::Result;
use crate::math::Matrix3;
use crate::vector::Vector3;
use std::fmt;
use std::ops::Mul;

/// A rigid transform: rotation, then translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CFrame {
    /// The world-space position of the frame's origin.
    pub position: Vector3,
    /// The world-space orientation of the frame's axes.
    pub rotation: Matrix3,
}

impl Default for CFrame {
    fn default() -> Self {
        CFrame::identity()
    }
}

impl CFrame {
    /// The identity frame at the origin.
    pub fn identity() -> Self {
        CFrame { position: Vector3::ZERO, rotation: Matrix3::identity() }
    }

    /// A frame with the given position and rotation.
    pub fn new(position: Vector3, rotation: Matrix3) -> Self {
        CFrame { position, rotation }
    }

    /// A frame translated to `position`, without any rotation.
    pub fn from_position(position: Vector3) -> Self {
        CFrame { position, rotation: Matrix3::identity() }
    }

    /// Equivalent of `CFrame.new(x, y, z)`.
    pub fn from_xyz(x: f32, y: f32, z: f32) -> Self {
        CFrame::from_position(Vector3::new(x, y, z))
    }

    /// Equivalent of `CFrame.Angles(rx, ry, rz)` at the origin.
    pub fn angles(rx: f32, ry: f32, rz: f32) -> Self {
        CFrame { position: Vector3::ZERO, rotation: Matrix3::from_euler_xyz(rx, ry, rz) }
    }

    /// A frame at `position` rotated by the three Euler angles, `CFrame.fromEulerAnglesXYZ`.
    pub fn from_position_angles(position: Vector3, rx: f32, ry: f32, rz: f32) -> Self {
        CFrame { position, rotation: Matrix3::from_euler_xyz(rx, ry, rz) }
    }

    /// `CFrame.lookAt(position, target)`: the frame looks at `target` with world up = `+Y`.
    pub fn look_at(position: Vector3, target: Vector3) -> Self {
        CFrame::look_at_with_up(position, target, Vector3::Y)
    }

    /// `CFrame.lookAt(position, target, up)`, tolerating a degenerate up hint.
    pub fn look_at_with_up(position: Vector3, target: Vector3, up: Vector3) -> Self {
        let direction = target - position;
        if direction == Vector3::ZERO {
            return CFrame::from_position(position);
        }
        CFrame { position, rotation: Matrix3::from_look(direction, up) }
    }

    /// The direction the frame looks in (`CFrame.LookVector`), i.e. `-Z` of the frame.
    pub fn look_vector(self) -> Vector3 {
        -self.rotation.z
    }

    /// The frame's local X axis (`CFrame.RightVector`).
    pub fn right_vector(self) -> Vector3 {
        self.rotation.x
    }

    /// The frame's local Y axis (`CFrame.UpVector`).
    pub fn up_vector(self) -> Vector3 {
        self.rotation.y
    }

    /// Applies the frame to a point: `R * point + position`.
    pub fn transform_point(self, point: Vector3) -> Vector3 {
        self.rotation.mul_vector(point) + self.position
    }

    /// Applies only the rotation to a direction vector (no translation).
    pub fn transform_vector(self, vector: Vector3) -> Vector3 {
        self.rotation.mul_vector(vector)
    }

    /// The inverse transform.
    pub fn inverse(self) -> Self {
        let rotation = self.rotation.transpose();
        CFrame { position: -rotation.mul_vector(self.position), rotation }
    }

    /// Brings a world-space point into this frame's local space.
    pub fn inverse_transform_point(self, point: Vector3) -> Vector3 {
        self.rotation.transpose().mul_vector(point - self.position)
    }

    /// The 12 numbers a `.rbxlx` `CoordinateFrame` holds: position, then the rotation rows.
    pub fn to_rows(self) -> [f32; 12] {
        let rotation = self.rotation.to_rows();
        [
            self.position.x,
            self.position.y,
            self.position.z,
            rotation[0],
            rotation[1],
            rotation[2],
            rotation[3],
            rotation[4],
            rotation[5],
            rotation[6],
            rotation[7],
            rotation[8],
        ]
    }

    /// Reads the 12 numbers of a serialised `CFrame`.
    pub fn from_rows(rows: &[f32; 12]) -> Self {
        CFrame {
            position: Vector3::new(rows[0], rows[1], rows[2]),
            rotation: Matrix3::from_rows([
                rows[3], rows[4], rows[5], rows[6], rows[7], rows[8], rows[9], rows[10], rows[11],
            ]),
        }
    }

    /// Keeps the rotation, replaces the position.
    pub fn with_position(self, position: Vector3) -> Self {
        CFrame { position, rotation: self.rotation }
    }

    /// Parses 12 comma separated numbers (the format [`CFrame::to_rows`] produces).
    pub fn parse_rows(text: &str) -> Result<Self> {
        let values = crate::vector::parse_components(text)?;
        if values.len() != 12 {
            return Err(crate::err!("expected 12 numbers for a CFrame, got {}", values.len()));
        }
        let mut rows = [0.0_f32; 12];
        rows.copy_from_slice(&values);
        Ok(CFrame::from_rows(&rows))
    }
}

impl Mul for CFrame {
    type Output = CFrame;
    fn mul(self, other: CFrame) -> CFrame {
        CFrame {
            position: self.transform_point(other.position),
            rotation: self.rotation.mul_matrix(other.rotation),
        }
    }
}

impl fmt::Display for CFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CFrame({})", self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radians;

    fn close(a: Vector3, b: Vector3) -> bool {
        (a - b).abs().max_component() < 1e-5
    }

    #[test]
    fn transform_point_translates_and_rotates() {
        let frame = CFrame::from_position(Vector3::new(0.0, 5.0, 0.0));
        assert!(close(frame.transform_point(Vector3::X), Vector3::new(1.0, 5.0, 0.0)));
    }

    #[test]
    fn inverse_undoes_the_transform() {
        let frame = CFrame::from_position_angles(
            Vector3::new(3.0, -2.0, 7.0),
            radians(15.0),
            radians(42.0),
            radians(-8.0),
        );
        let point = Vector3::new(1.5, 4.0, -9.0);
        let round_trip = frame.inverse().transform_point(frame.transform_point(point));
        assert!(close(round_trip, point), "got {}", round_trip);
    }

    #[test]
    fn composition_applies_the_right_hand_frame_first() {
        let parent = CFrame::from_xyz(10.0, 0.0, 0.0);
        let child = CFrame::from_xyz(0.0, 2.0, 0.0);
        assert!(close((parent * child).position, Vector3::new(10.0, 2.0, 0.0)));
    }

    #[test]
    fn look_vector_points_at_the_target() {
        let frame = CFrame::look_at(Vector3::ZERO, Vector3::new(0.0, 0.0, -5.0));
        assert!(close(frame.look_vector(), Vector3::new(0.0, 0.0, -1.0)));
    }

    #[test]
    fn rows_round_trip() {
        let frame =
            CFrame::from_position_angles(Vector3::new(1.0, 2.0, 3.0), 0.1, 0.2, 0.3);
        assert_eq!(CFrame::from_rows(&frame.to_rows()), frame);
    }

    #[test]
    fn parse_rows_reads_twelve_numbers() {
        let frame = CFrame::from_rows(&[1.0, 2.0, 3.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let text = frame
            .to_rows()
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<String>>()
            .join(", ");
        assert_eq!(CFrame::parse_rows(&text).unwrap(), frame);
        assert!(CFrame::parse_rows("1, 2, 3").is_err());
    }
}
