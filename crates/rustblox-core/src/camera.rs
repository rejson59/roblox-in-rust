//! A pinhole camera with a look-at basis, shared by the renderer and the CLI.
//!
//! The camera works in Roblox's right-handed world (+Y up, looking down -Z at identity).
//! [`Camera::view_space`] moves a world point into the camera's own frame, where `x` grows to
//! the right, `y` grows up and `z` is the distance along the view direction. Projection is a
//! plain perspective divide, so no matrix inversions are needed anywhere.

use crate::aabb::Aabb;
use crate::radians;
use crate::vector::Vector3;

/// A camera looking from `position` towards `target`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Where the camera stands.
    pub position: Vector3,
    /// What it looks at.
    pub target: Vector3,
    /// Which way is up (usually `+Y`).
    pub up: Vector3,
    /// Vertical field of view, in degrees.
    pub fov_y_degrees: f32,
    /// Near clipping distance.
    pub z_near: f32,
    /// Far clipping distance.
    pub z_far: f32,
}

/// A projected point: normalised device coordinates plus the view-space depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectedPoint {
    /// Horizontal position in `-1.0..=1.0` (`-1` is the left edge).
    pub x: f32,
    /// Vertical position in `-1.0..=1.0` (`-1` is the bottom edge).
    pub y: f32,
    /// View-space distance from the camera (always positive when the projection succeeds).
    pub depth: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            position: Vector3::new(0.0, 5.0, 15.0),
            target: Vector3::ZERO,
            up: Vector3::Y,
            fov_y_degrees: 70.0,
            z_near: 0.1,
            z_far: 20_000.0,
        }
    }
}

impl Camera {
    /// A camera at `position` looking at `target` with the given vertical field of view.
    pub fn new(position: Vector3, target: Vector3, fov_y_degrees: f32) -> Self {
        Camera {
            position,
            target,
            up: Vector3::Y,
            fov_y_degrees,
            ..Camera::default()
        }
    }

    /// A camera at `position` looking at `target`.
    pub fn look_at(position: Vector3, target: Vector3) -> Self {
        Camera { position, target, up: Vector3::Y, ..Camera::default() }
    }

    /// A camera orbiting `target`: `yaw` turns around the world Y axis, `pitch` raises the
    /// camera above the horizon, both in degrees.
    pub fn orbit(target: Vector3, yaw_degrees: f32, pitch_degrees: f32, distance: f32) -> Self {
        let yaw = radians(yaw_degrees);
        let pitch = radians(pitch_degrees.clamp(-89.0, 89.0));
        let direction =
            Vector3::new(pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos());
        let position = target + direction * distance.max(0.001);
        Camera { position, target, up: Vector3::Y, ..Camera::default() }
    }

    /// A camera framed on `bounds`, using `yaw`/`pitch` for the viewing angle and `aspect`
    /// to guarantee that the whole box fits both horizontally and vertically.
    pub fn framing_orbit(
        bounds: &Aabb,
        yaw_degrees: f32,
        pitch_degrees: f32,
        aspect: f32,
        fov_y_degrees: f32,
    ) -> Self {
        let target = bounds.center();
        let radius = bounds.radius().max(1.0);
        let half_fov_y = radians(fov_y_degrees.clamp(1.0, 179.0)) * 0.5;
        let half_fov_x = ((half_fov_y.tan() * aspect.max(0.01)).atan()).max(1e-3);
        // Fit the bounding *sphere*: the camera must sit `radius / sin(half fov)` away for the
        // whole sphere to stay inside the cone, which fits any box inside it too. Taking the
        // larger of the two requirements covers narrow viewports as well.
        let distance_y = radius / half_fov_y.sin().max(1e-3);
        let distance_x = radius / half_fov_x.sin().max(1e-3);
        let distance = distance_y.max(distance_x) * 1.05;
        let mut camera = Camera::orbit(target, yaw_degrees, pitch_degrees, distance);
        camera.fov_y_degrees = fov_y_degrees;
        camera
    }

    /// The camera basis: right, up and forward, all unit length and orthonormal.
    pub fn basis(&self) -> (Vector3, Vector3, Vector3) {
        let forward = (self.target - self.position).unit();
        let forward = if forward == Vector3::ZERO { -Vector3::Z } else { forward };
        let mut right = forward.cross(self.up).unit();
        if right == Vector3::ZERO {
            // Looking straight up or down: pick any perpendicular axis.
            right = forward.cross(Vector3::Z).unit();
            if right == Vector3::ZERO {
                right = Vector3::X;
            }
        }
        let up = right.cross(forward);
        (right, up, forward)
    }

    /// The direction the camera looks in.
    pub fn forward(&self) -> Vector3 {
        self.basis().2
    }

    /// Moves a world point into view space (`x` right, `y` up, `z` forward).
    pub fn view_space(&self, point: Vector3) -> Vector3 {
        let (right, up, forward) = self.basis();
        let relative = point - self.position;
        Vector3::new(relative.dot(right), relative.dot(up), relative.dot(forward))
    }

    /// The focal length in pixels for a vertical field of view and a viewport height.
    pub fn focal_length(&self, height: f32) -> f32 {
        let half_fov = radians(self.fov_y_degrees.clamp(1.0, 179.0)) * 0.5;
        (height * 0.5) / half_fov.tan()
    }

    /// Projects a world point to normalised device coordinates.
    ///
    /// Returns `None` when the point is behind the near plane or past the far plane; callers
    /// clip triangles before asking, so a partial triangle still renders.
    pub fn project(&self, point: Vector3, aspect: f32) -> Option<ProjectedPoint> {
        let view = self.view_space(point);
        if view.z < self.z_near || view.z > self.z_far {
            return None;
        }
        let focal = 1.0 / (radians(self.fov_y_degrees.clamp(1.0, 179.0)) * 0.5).tan();
        Some(ProjectedPoint {
            x: focal * view.x / (view.z * aspect.max(0.01)),
            y: focal * view.y / view.z,
            depth: view.z,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_space_centres_the_target() {
        let camera = Camera::look_at(Vector3::new(0.0, 0.0, 10.0), Vector3::ZERO);
        let view = camera.view_space(Vector3::ZERO);
        assert!((view.x).abs() < 1e-5);
        assert!((view.y).abs() < 1e-5);
        assert!((view.z - 10.0).abs() < 1e-5);
    }

    #[test]
    fn projection_maps_the_edge_of_the_frustum_to_one() {
        // 90 degree vertical FOV: at 10 units away, 10 units up is exactly the top edge.
        let mut camera = Camera::look_at(Vector3::ZERO, Vector3::new(0.0, 0.0, -1.0));
        camera.fov_y_degrees = 90.0;
        let projected = camera.project(Vector3::new(0.0, 10.0, -10.0), 1.0).unwrap();
        assert!((projected.y - 1.0).abs() < 1e-5, "got {}", projected.y);
        assert!((projected.depth - 10.0).abs() < 1e-5);
    }

    #[test]
    fn points_behind_the_camera_are_rejected() {
        let camera = Camera::look_at(Vector3::ZERO, Vector3::new(0.0, 0.0, -1.0));
        assert!(camera.project(Vector3::new(0.0, 0.0, 5.0), 1.6).is_none());
    }

    #[test]
    fn framing_orbit_fits_the_bounds() {
        let bounds = Aabb::from_center_size(Vector3::new(0.0, 0.0, 0.0), Vector3::splat(100.0));
        let camera = Camera::framing_orbit(&bounds, 45.0, 30.0, 16.0 / 9.0, 70.0);
        for corner in bounds.corners() {
            let projected = camera.project(corner, 16.0 / 9.0).expect("corner in front");
            assert!(projected.x.abs() <= 1.0 && projected.y.abs() <= 1.0, "corner outside the frame");
        }
    }
}
