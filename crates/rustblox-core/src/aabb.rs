//! Axis-aligned bounding boxes, used to frame the camera and to cull geometry.

use crate::vector::Vector3;

/// An axis-aligned bounding box.
///
/// [`Aabb::empty`] starts inverted (min above max) so that the first [`Aabb::expand_point`]
/// defines the box; [`Aabb::is_empty`] reports that state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    /// The corner with the smallest coordinates.
    pub min: Vector3,
    /// The corner with the largest coordinates.
    pub max: Vector3,
}

impl Aabb {
    /// A box spanning exactly `min..max` (the arguments are sorted).
    pub fn new(min: Vector3, max: Vector3) -> Self {
        Aabb { min: min.min(max), max: max.max(min) }
    }

    /// The inverted box that contains nothing yet.
    pub fn empty() -> Self {
        Aabb {
            min: Vector3::splat(f32::INFINITY),
            max: Vector3::splat(f32::NEG_INFINITY),
        }
    }

    /// A zero-sized box at `point`.
    pub fn from_point(point: Vector3) -> Self {
        Aabb { min: point, max: point }
    }

    /// A box around `center` with the given full `size`.
    pub fn from_center_size(center: Vector3, size: Vector3) -> Self {
        let half = size.abs() * 0.5;
        Aabb { min: center - half, max: center + half }
    }

    /// `true` when the box has not been expanded yet.
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }

    /// Grows the box so that it contains `point`.
    pub fn expand_point(&mut self, point: Vector3) {
        self.min = self.min.min(point);
        self.max = self.max.max(point);
    }

    /// Grows the box so that it contains `other`.
    pub fn expand_aabb(&mut self, other: Aabb) {
        if other.is_empty() {
            return;
        }
        self.expand_point(other.min);
        self.expand_point(other.max);
    }

    /// The smallest box containing both boxes.
    pub fn union(&self, other: Aabb) -> Aabb {
        let mut merged = *self;
        merged.expand_aabb(other);
        merged
    }

    /// The centre of the box (the origin for an empty box).
    pub fn center(&self) -> Vector3 {
        if self.is_empty() {
            Vector3::ZERO
        } else {
            (self.min + self.max) * 0.5
        }
    }

    /// The full size of the box.
    pub fn size(&self) -> Vector3 {
        if self.is_empty() {
            Vector3::ZERO
        } else {
            self.max - self.min
        }
    }

    /// Distance from the centre to a corner; handy as a camera orbit radius.
    pub fn radius(&self) -> f32 {
        self.size().length() * 0.5
    }

    /// Whether `point` lies inside (inclusive).
    pub fn contains(&self, point: Vector3) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
            && point.z >= self.min.z
            && point.z <= self.max.z
    }

    /// The eight corners of the box.
    pub fn corners(&self) -> [Vector3; 8] {
        [
            Vector3::new(self.min.x, self.min.y, self.min.z),
            Vector3::new(self.max.x, self.min.y, self.min.z),
            Vector3::new(self.min.x, self.max.y, self.min.z),
            Vector3::new(self.max.x, self.max.y, self.min.z),
            Vector3::new(self.min.x, self.min.y, self.max.z),
            Vector3::new(self.max.x, self.min.y, self.max.z),
            Vector3::new(self.min.x, self.max.y, self.max.z),
            Vector3::new(self.max.x, self.max.y, self.max.z),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_box_expands_from_the_first_point() {
        let mut bounds = Aabb::empty();
        assert!(bounds.is_empty());
        bounds.expand_point(Vector3::new(1.0, 2.0, 3.0));
        assert!(!bounds.is_empty());
        assert_eq!(bounds.min, bounds.max);
        bounds.expand_point(Vector3::new(-1.0, 5.0, 0.0));
        assert_eq!(bounds.min, Vector3::new(-1.0, 2.0, 0.0));
        assert_eq!(bounds.max, Vector3::new(1.0, 5.0, 3.0));
    }

    #[test]
    fn center_and_size() {
        let bounds = Aabb::from_center_size(Vector3::new(0.0, 10.0, 0.0), Vector3::splat(20.0));
        assert_eq!(bounds.center(), Vector3::new(0.0, 10.0, 0.0));
        assert_eq!(bounds.size(), Vector3::splat(20.0));
        assert!(bounds.contains(Vector3::new(9.0, 19.0, 9.0)));
        assert!(!bounds.contains(Vector3::new(11.0, 19.0, 9.0)));
    }

    #[test]
    fn union_of_empty_and_real_box() {
        let real = Aabb::from_point(Vector3::ZERO);
        let merged = Aabb::empty().union(real);
        assert_eq!(merged, real);
    }
}
