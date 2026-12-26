//! A 3x3 rotation matrix, stored as its three basis *columns* (`x`, `y`, `z`).
//!
//! Roblox's `CFrame` is a rotation matrix plus a translation, and its rotation matrix is
//! exactly this layout: the columns are the object's RightVector, UpVector and the negated
//! LookVector. Keeping the storage column-major makes the "rotate a point" operation a
//! single linear combination, and makes `matrix * matrix` a plain multiplication of columns.

use crate::vector::Vector3;
use std::ops::Mul;

/// A 3x3 rotation matrix whose columns are the object-space X, Y and Z axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3 {
    /// Column 0: the object's X axis (`CFrame.RightVector`).
    pub x: Vector3,
    /// Column 1: the object's Y axis (`CFrame.UpVector`).
    pub y: Vector3,
    /// Column 2: the object's Z axis, i.e. `-CFrame.LookVector`.
    pub z: Vector3,
}

impl Default for Matrix3 {
    fn default() -> Self {
        Matrix3::identity()
    }
}

impl Matrix3 {
    /// The identity rotation.
    pub fn identity() -> Self {
        Matrix3 { x: Vector3::X, y: Vector3::Y, z: Vector3::Z }
    }

    /// Builds a matrix from its three columns.
    pub fn from_columns(x: Vector3, y: Vector3, z: Vector3) -> Self {
        Matrix3 { x, y, z }
    }

    /// Builds a matrix from row-major values, the way `.rbxlx` files store `CFrame`
    /// rotations (`R00 R01 R02 R10 R11 R12 R20 R21 R22`).
    pub fn from_rows(rows: [f32; 9]) -> Self {
        Matrix3 {
            x: Vector3::new(rows[0], rows[3], rows[6]),
            y: Vector3::new(rows[1], rows[4], rows[7]),
            z: Vector3::new(rows[2], rows[5], rows[8]),
        }
    }

    /// The matrix as row-major values (the inverse of [`Matrix3::from_rows`]).
    pub fn to_rows(self) -> [f32; 9] {
        [
            self.x.x, self.y.x, self.z.x, self.x.y, self.y.y, self.z.y, self.x.z, self.y.z,
            self.z.z,
        ]
    }

    /// Rotation of `angle` radians around the X axis.
    pub fn rotation_x(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Matrix3::from_columns(
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(0.0, cos, sin),
            Vector3::new(0.0, -sin, cos),
        )
    }

    /// Rotation of `angle` radians around the Y axis.
    pub fn rotation_y(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Matrix3::from_columns(
            Vector3::new(cos, 0.0, -sin),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(sin, 0.0, cos),
        )
    }

    /// Rotation of `angle` radians around the Z axis.
    pub fn rotation_z(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Matrix3::from_columns(
            Vector3::new(cos, sin, 0.0),
            Vector3::new(-sin, cos, 0.0),
            Vector3::new(0.0, 0.0, 1.0),
        )
    }

    /// `CFrame.fromEulerAnglesXYZ`: X first, then Y, then Z, i.e. `Rx * Ry * Rz`.
    pub fn from_euler_xyz(x: f32, y: f32, z: f32) -> Self {
        Matrix3::rotation_x(x).mul_matrix(Matrix3::rotation_y(y)).mul_matrix(Matrix3::rotation_z(z))
    }

    /// Rotation of `angle` radians around an arbitrary axis (Rodrigues' formula).
    pub fn from_axis_angle(axis: Vector3, angle: f32) -> Self {
        let axis = axis.unit();
        if axis == Vector3::ZERO {
            return Matrix3::identity();
        }
        let (sin, cos) = angle.sin_cos();
        let one_minus_cos = 1.0 - cos;
        let (x, y, z) = (axis.x, axis.y, axis.z);
        Matrix3::from_rows([
            cos + x * x * one_minus_cos,
            x * y * one_minus_cos - z * sin,
            x * z * one_minus_cos + y * sin,
            y * x * one_minus_cos + z * sin,
            cos + y * y * one_minus_cos,
            y * z * one_minus_cos - x * sin,
            z * x * one_minus_cos - y * sin,
            z * y * one_minus_cos + x * sin,
            cos + z * z * one_minus_cos,
        ])
    }

    /// Builds a rotation from the direction an object faces and a world up hint.
    ///
    /// `look` is the direction the object looks in (Roblox's `LookVector`), so the stored
    /// Z column is `-look`.
    pub fn from_look(look: Vector3, up_hint: Vector3) -> Self {
        let back = -look.unit();
        let mut right = up_hint.cross(back).unit();
        if right == Vector3::ZERO {
            // `look` is parallel to `up_hint`: pick any perpendicular axis instead of
            // producing NaNs.
            right = back.cross(Vector3::X).unit();
            if right == Vector3::ZERO {
                right = back.cross(Vector3::Z).unit();
            }
        }
        let up = back.cross(right);
        Matrix3::from_columns(right, up, back)
    }

    /// Rotates a vector: `x * v.x + y * v.y + z * v.z`.
    pub fn mul_vector(self, vector: Vector3) -> Vector3 {
        self.x * vector.x + self.y * vector.y + self.z * vector.z
    }

    /// Matrix product `self * other`.
    pub fn mul_matrix(self, other: Matrix3) -> Matrix3 {
        Matrix3::from_columns(
            self.mul_vector(other.x),
            self.mul_vector(other.y),
            self.mul_vector(other.z),
        )
    }

    /// The transposed matrix. For a pure rotation this is also its inverse.
    pub fn transpose(self) -> Matrix3 {
        Matrix3::from_columns(
            Vector3::new(self.x.x, self.y.x, self.z.x),
            Vector3::new(self.x.y, self.y.y, self.z.y),
            Vector3::new(self.x.z, self.y.z, self.z.z),
        )
    }

    /// The inverse of this matrix, assuming it is orthonormal (a rotation).
    pub fn inverse_rotation(self) -> Matrix3 {
        self.transpose()
    }
}

impl Mul for Matrix3 {
    type Output = Matrix3;
    fn mul(self, other: Matrix3) -> Matrix3 {
        self.mul_matrix(other)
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
    fn identity_leaves_vectors_alone() {
        let v = Vector3::new(1.0, -2.0, 3.5);
        assert_eq!(Matrix3::identity().mul_vector(v), v);
    }

    #[test]
    fn rotation_y_quarter_turn_maps_x_to_minus_z() {
        let rotated = Matrix3::rotation_y(radians(90.0)).mul_vector(Vector3::X);
        assert!(close(rotated, Vector3::new(0.0, 0.0, -1.0)), "got {}", rotated);
    }

    #[test]
    fn rows_round_trip() {
        let matrix = Matrix3::from_euler_xyz(0.3, -0.4, 0.5);
        assert_eq!(Matrix3::from_rows(matrix.to_rows()), matrix);
    }

    #[test]
    fn euler_xyz_matches_the_composition_order() {
        let (x, y, z) = (radians(20.0), radians(-35.0), radians(10.0));
        let expected =
            Matrix3::rotation_x(x).mul_matrix(Matrix3::rotation_y(y)).mul_matrix(Matrix3::rotation_z(z));
        assert_eq!(Matrix3::from_euler_xyz(x, y, z), expected);
    }

    #[test]
    fn transpose_inverts_a_rotation() {
        let matrix = Matrix3::from_euler_xyz(0.2, 0.1, -0.7);
        let v = Vector3::new(3.0, -1.0, 2.0);
        assert!(close(matrix.transpose().mul_vector(matrix.mul_vector(v)), v));
    }

    #[test]
    fn from_look_points_the_look_vector_at_the_target() {
        let matrix = Matrix3::from_look(Vector3::new(1.0, 0.0, 0.0), Vector3::Y);
        let look = -matrix.z;
        assert!(close(look, Vector3::X), "got {}", look);
        // The basis stays right-handed: x cross y == z.
        assert!(close(matrix.x.cross(matrix.y), matrix.z));
    }
}
