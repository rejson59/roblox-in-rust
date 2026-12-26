//! Geometry for every `Enum.PartType` shape: block, ball, cylinder, wedge, corner wedge.
//!
//! All functions take a part's `CFrame`, its `size` and its colour, and return world-space
//! [`Face`]s. Shapes are generated in the part's local space (centred on the origin, half
//! extents on each axis) and then transformed, so a rotated part carries its shape with it.
//!
//! Conventions, matching Studio:
//!
//! * **Block** — the box, 12 triangles.
//! * **Wedge** — the vertical face sits at `-Z`, the slope runs from the `+Z` bottom edge up to
//!   the `-Z` top edge; 8 triangles.
//! * **CornerWedge** — the same as a wedge, but the top edge collapses to the single corner at
//!   `(+X, +Y, -Z)`; 6 triangles.
//! * **Cylinder** — a prism whose circular cross-section lies in the `XZ` plane (Roblox
//!   cylinders are upright), 16 segments by default; `4 * segments` triangles.
//! * **Ball** — a latitude/longitude sphere, 16 lines of longitude and 8 of latitude;
//!   `2 * segments * (rings - 2) + 2 * segments` triangles.
//!
//! Meshes (`MeshPart`, `UnionOperation`, `SpecialMesh`) are still drawn as blocks: their
//! geometry lives in a separate mesh asset, not in the place file.

use crate::scene::Face;
use rustblox_core::{CFrame, Color3, PartType, Vector3};

/// How many segments a cylinder gets.
pub const CYLINDER_SEGMENTS: usize = 16;
/// How many lines of longitude a ball gets.
pub const BALL_SEGMENTS: usize = 16;
/// How many lines of latitude a ball gets (including the two poles).
pub const BALL_RINGS: usize = 8;

/// Builds the triangles for one part.
pub fn part_faces(
    shape: PartType,
    cframe: CFrame,
    size: Vector3,
    color: Color3,
    studs_per_tile: f32,
) -> Vec<Face> {
    match shape {
        PartType::Block => block_faces(cframe, size, color, studs_per_tile),
        PartType::Ball => ball_faces(cframe, size, color, studs_per_tile),
        PartType::Cylinder => cylinder_faces(cframe, size, color, studs_per_tile),
        PartType::Wedge => wedge_faces(cframe, size, color, studs_per_tile),
        PartType::CornerWedge => corner_wedge_faces(cframe, size, color, studs_per_tile),
    }
}

/// The twelve triangles of a box.
pub fn block_faces(cframe: CFrame, size: Vector3, color: Color3, studs_per_tile: f32) -> Vec<Face> {
    let half = size.abs() * 0.5;
    // Local-space corners: bottom ring first, then the top ring.
    let corners = [
        Vector3::new(-half.x, -half.y, -half.z),
        Vector3::new(half.x, -half.y, -half.z),
        Vector3::new(-half.x, half.y, -half.z),
        Vector3::new(half.x, half.y, -half.z),
        Vector3::new(-half.x, -half.y, half.z),
        Vector3::new(half.x, -half.y, half.z),
        Vector3::new(-half.x, half.y, half.z),
        Vector3::new(half.x, half.y, half.z),
    ];

    // Two triangles per side: -Z, +Z, -X, +X, -Y, +Y.
    const SIDES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
    ];
    const NORMALS: [[f32; 3]; 6] = [
        [0.0, 0.0, -1.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];

    let mut faces = Vec::with_capacity(12);
    for (side, normal) in SIDES.iter().zip(NORMALS.iter()) {
        let quad = [
            corners[side[0]],
            corners[side[1]],
            corners[side[2]],
            corners[side[3]],
        ];
        let normal = Vector3::new(normal[0], normal[1], normal[2]);
        push_quad(&mut faces, cframe, quad, normal, color, studs_per_tile);
    }
    faces
}

/// The eight triangles of a wedge (triangular prism).
pub fn wedge_faces(cframe: CFrame, size: Vector3, color: Color3, studs_per_tile: f32) -> Vec<Face> {
    let half = size.abs() * 0.5;
    let back_bottom_left = Vector3::new(-half.x, -half.y, -half.z);
    let back_bottom_right = Vector3::new(half.x, -half.y, -half.z);
    let back_top_left = Vector3::new(-half.x, half.y, -half.z);
    let back_top_right = Vector3::new(half.x, half.y, -half.z);
    let front_bottom_left = Vector3::new(-half.x, -half.y, half.z);
    let front_bottom_right = Vector3::new(half.x, -half.y, half.z);

    let mut faces = Vec::with_capacity(8);
    // Bottom.
    push_quad(
        &mut faces,
        cframe,
        [back_bottom_left, back_bottom_right, front_bottom_right, front_bottom_left],
        Vector3::new(0.0, -1.0, 0.0),
        color,
        studs_per_tile,
    );
    // Vertical back face.
    push_quad(
        &mut faces,
        cframe,
        [back_bottom_left, back_bottom_right, back_top_right, back_top_left],
        Vector3::new(0.0, 0.0, -1.0),
        color,
        studs_per_tile,
    );
    // The slope, from the front bottom edge up to the back top edge.
    let slope_normal = Vector3::new(0.0, half.y, half.z).unit();
    push_quad(
        &mut faces,
        cframe,
        [front_bottom_left, front_bottom_right, back_top_right, back_top_left],
        slope_normal,
        color,
        studs_per_tile,
    );
    // The two triangular sides.
    push_triangle(
        &mut faces,
        cframe,
        [back_bottom_left, back_top_left, front_bottom_left],
        Vector3::new(-1.0, 0.0, 0.0),
        color,
        studs_per_tile,
    );
    push_triangle(
        &mut faces,
        cframe,
        [back_bottom_right, front_bottom_right, back_top_right],
        Vector3::new(1.0, 0.0, 0.0),
        color,
        studs_per_tile,
    );
    faces
}

/// The six triangles of a corner wedge: a wedge whose top edge collapses to one corner.
pub fn corner_wedge_faces(
    cframe: CFrame,
    size: Vector3,
    color: Color3,
    studs_per_tile: f32,
) -> Vec<Face> {
    let half = size.abs() * 0.5;
    let apex = Vector3::new(half.x, half.y, -half.z);
    let back_bottom_left = Vector3::new(-half.x, -half.y, -half.z);
    let back_bottom_right = Vector3::new(half.x, -half.y, -half.z);
    let front_bottom_right = Vector3::new(half.x, -half.y, half.z);
    let front_bottom_left = Vector3::new(-half.x, -half.y, half.z);

    let mut faces = Vec::with_capacity(6);
    push_quad(
        &mut faces,
        cframe,
        [back_bottom_left, back_bottom_right, front_bottom_right, front_bottom_left],
        Vector3::new(0.0, -1.0, 0.0),
        color,
        studs_per_tile,
    );
    push_triangle(
        &mut faces,
        cframe,
        [back_bottom_left, back_bottom_right, apex],
        Vector3::new(0.0, 0.0, -1.0),
        color,
        studs_per_tile,
    );
    push_triangle(
        &mut faces,
        cframe,
        [back_bottom_right, front_bottom_right, apex],
        Vector3::new(1.0, 0.0, 0.0),
        color,
        studs_per_tile,
    );
    let slope_normal = Vector3::new(half.x, half.y, half.z).unit();
    push_triangle(
        &mut faces,
        cframe,
        [front_bottom_right, front_bottom_left, apex],
        slope_normal,
        color,
        studs_per_tile,
    );
    push_triangle(
        &mut faces,
        cframe,
        [front_bottom_left, back_bottom_left, apex],
        Vector3::new(-1.0, 0.0, 0.0),
        color,
        studs_per_tile,
    );
    faces
}

/// An upright prism with a circular cross-section in the `XZ` plane.
pub fn cylinder_faces(cframe: CFrame, size: Vector3, color: Color3, studs_per_tile: f32) -> Vec<Face> {
    let half = size.abs() * 0.5;
    let radius_x = half.x;
    let radius_z = half.z;
    let ring = |angle: f32, y: f32| {
        Vector3::new(radius_x * angle.cos(), y, radius_z * angle.sin())
    };

    let mut faces = Vec::with_capacity(CYLINDER_SEGMENTS * 4);
    for segment in 0..CYLINDER_SEGMENTS {
        let start = segment as f32 / CYLINDER_SEGMENTS as f32 * std::f32::consts::TAU;
        let end = (segment + 1) as f32 / CYLINDER_SEGMENTS as f32 * std::f32::consts::TAU;
        let bottom_start = ring(start, -half.y);
        let bottom_end = ring(end, -half.y);
        let top_start = ring(start, half.y);
        let top_end = ring(end, half.y);
        let middle = start + (end - start) * 0.5;
        let mut normal = Vector3::new(radius_z * middle.cos(), 0.0, radius_x * middle.sin());
        if normal.length_squared() > 0.0 {
            normal = normal.unit();
        }
        push_quad(
            &mut faces,
            cframe,
            [bottom_start, bottom_end, top_end, top_start],
            normal,
            color,
            studs_per_tile,
        );
        // Caps: a fan around the centre, one triangle per segment.
        push_triangle(
            &mut faces,
            cframe,
            [
                Vector3::new(0.0, half.y, 0.0),
                top_start,
                top_end,
            ],
            Vector3::new(0.0, 1.0, 0.0),
            color,
            studs_per_tile,
        );
        push_triangle(
            &mut faces,
            cframe,
            [
                Vector3::new(0.0, -half.y, 0.0),
                bottom_end,
                bottom_start,
            ],
            Vector3::new(0.0, -1.0, 0.0),
            color,
            studs_per_tile,
        );
    }
    faces
}

/// A latitude/longitude sphere.
pub fn ball_faces(cframe: CFrame, size: Vector3, color: Color3, studs_per_tile: f32) -> Vec<Face> {
    let half = size.abs() * 0.5;
    let point = |ring: usize, segment: usize| {
        // Ring 0 is the north pole, ring BALL_RINGS is the south pole.
        let latitude = std::f32::consts::PI * ring as f32 / BALL_RINGS as f32;
        let longitude = std::f32::consts::TAU * segment as f32 / BALL_SEGMENTS as f32;
        Vector3::new(
            half.x * latitude.sin() * longitude.cos(),
            half.y * latitude.cos(),
            half.z * latitude.sin() * longitude.sin(),
        )
    };

    let mut faces = Vec::new();
    for ring in 0..BALL_RINGS {
        for segment in 0..BALL_SEGMENTS {
            let next_segment = (segment + 1) % BALL_SEGMENTS;
            let top_a = point(ring, segment);
            let top_b = point(ring, next_segment);
            let bottom_a = point(ring + 1, next_segment);
            let bottom_b = point(ring + 1, segment);
            let normal = (top_a + top_b + bottom_a + bottom_b) * 0.25;
            let normal = if normal.length_squared() > 0.0 {
                Vector3::new(normal.x / half.x.max(1e-6), normal.y / half.y.max(1e-6), normal.z / half.z.max(1e-6)).unit()
            } else {
                Vector3::new(0.0, 1.0, 0.0)
            };
            if ring == 0 {
                push_triangle(&mut faces, cframe, [top_a, bottom_b, bottom_a], normal, color, studs_per_tile);
            } else if ring + 1 == BALL_RINGS {
                // The bottom ring degenerates to the south pole.
                push_triangle(&mut faces, cframe, [top_a, top_b, bottom_b], normal, color, studs_per_tile);
            } else {
                push_quad(&mut faces, cframe, [top_a, top_b, bottom_a, bottom_b], normal, color, studs_per_tile);
            }
        }
    }
    faces
}

/// Adds two triangles for a quad, wound counter-clockwise when seen from `normal`.
#[allow(clippy::too_many_arguments)]
fn push_quad(
    faces: &mut Vec<Face>,
    cframe: CFrame,
    quad: [Vector3; 4],
    normal: Vector3,
    color: Color3,
    studs_per_tile: f32,
) {
    push_triangle(faces, cframe, [quad[0], quad[1], quad[2]], normal, color, studs_per_tile);
    push_triangle(faces, cframe, [quad[0], quad[2], quad[3]], normal, color, studs_per_tile);
}

/// Adds one triangle, mapping texture coordinates from the dominant axis of `normal`.
fn push_triangle(
    faces: &mut Vec<Face>,
    cframe: CFrame,
    local: [Vector3; 3],
    normal: Vector3,
    color: Color3,
    studs_per_tile: f32,
) {
    faces.push(Face {
        vertices: [
            cframe.transform_point(local[0]),
            cframe.transform_point(local[1]),
            cframe.transform_point(local[2]),
        ],
        color,
        uv: [
            planar_uv(normal, local[0], studs_per_tile),
            planar_uv(normal, local[1], studs_per_tile),
            planar_uv(normal, local[2], studs_per_tile),
        ],
    });
}

/// Projects a local-space point onto the two axes that `normal` points away from.
///
/// This is the cheap "planar mapping" every engine falls back to for untextured meshes, and it
/// is what makes a texture line up with the face it is drawn on instead of sliding across the
/// part. Coordinates are in tiles, so `studs_per_tile` divides them out.
fn planar_uv(normal: Vector3, point: Vector3, studs_per_tile: f32) -> [f32; 2] {
    let scale = if studs_per_tile > 0.0 {
        1.0 / studs_per_tile
    } else {
        1.0
    };
    let ax = normal.x.abs();
    let ay = normal.y.abs();
    let az = normal.z.abs();
    if ax >= ay && ax >= az {
        [point.z * scale, -point.y * scale]
    } else if ay >= az {
        [point.x * scale, -point.z * scale]
    } else {
        [point.x * scale, -point.y * scale]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes() -> Vector3 {
        Vector3::new(4.0, 2.0, 6.0)
    }

    fn count(shape: PartType) -> usize {
        part_faces(shape, CFrame::identity(), sizes(), Color3::grey(0.5), 1.0).len()
    }

    #[test]
    fn every_shape_has_the_documented_triangle_count() {
        assert_eq!(count(PartType::Block), 12);
        assert_eq!(count(PartType::Wedge), 8);
        assert_eq!(count(PartType::CornerWedge), 6);
        assert_eq!(count(PartType::Cylinder), CYLINDER_SEGMENTS * 4);
        assert_eq!(
            count(PartType::Ball),
            2 * BALL_SEGMENTS * (BALL_RINGS - 2) + 2 * BALL_SEGMENTS
        );
    }

    #[test]
    fn every_shape_stays_inside_the_parts_bounds() {
        for shape in PartType::ALL {
            let faces = part_faces(shape, CFrame::identity(), sizes(), Color3::grey(0.5), 1.0);
            for face in &faces {
                for vertex in &face.vertices {
                    assert!(vertex.x.abs() <= 2.0 + 1e-5, "{:?} x={}", shape, vertex.x);
                    assert!(vertex.y.abs() <= 1.0 + 1e-5, "{:?} y={}", shape, vertex.y);
                    assert!(vertex.z.abs() <= 3.0 + 1e-5, "{:?} z={}", shape, vertex.z);
                }
            }
        }
    }

    #[test]
    fn a_wedge_is_thin_at_the_top_of_its_front_face() {
        let faces = wedge_faces(CFrame::identity(), Vector3::new(4.0, 2.0, 6.0), Color3::grey(0.5), 1.0);
        let highest_at_front: f32 = faces
            .iter()
            .flat_map(|face| face.vertices.iter())
            .filter(|vertex| vertex.z > 2.5)
            .map(|vertex| vertex.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(highest_at_front <= -1.0 + 1e-5, "front top was {}", highest_at_front);
    }

    #[test]
    fn a_ball_is_round_in_every_axis() {
        let faces = ball_faces(CFrame::identity(), Vector3::splat(2.0), Color3::grey(0.5), 1.0);
        let farthest = faces
            .iter()
            .flat_map(|face| face.vertices.iter())
            .map(|vertex| vertex.length())
            .fold(0.0_f32, f32::max);
        assert!((farthest - 1.0).abs() < 1e-4, "radius was {}", farthest);
        // The poles are exactly on the axis.
        assert!(faces.iter().any(|face| face.vertices.iter().any(|v| (v.y - 1.0).abs() < 1e-5)));
    }

    #[test]
    fn rotation_carries_the_shape_with_it() {
        let rotated = CFrame::angles(0.0, rustblox_core::radians(90.0), 0.0);
        let faces = block_faces(rotated, Vector3::new(4.0, 2.0, 6.0), Color3::grey(0.5), 1.0);
        let widest_x = faces
            .iter()
            .flat_map(|face| face.vertices.iter())
            .map(|vertex| vertex.x.abs())
            .fold(0.0_f32, f32::max);
        // A 4x2x6 box turned 90 degrees around Y is 6 wide along X.
        assert!((widest_x - 3.0).abs() < 1e-4, "x extent was {}", widest_x);
    }

    #[test]
    fn texture_coordinates_follow_the_studs_per_tile() {
        let one = block_faces(CFrame::identity(), Vector3::splat(4.0), Color3::grey(0.5), 1.0);
        let two = block_faces(CFrame::identity(), Vector3::splat(4.0), Color3::grey(0.5), 2.0);
        let span = |faces: &[Face]| {
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for face in faces {
                for uv in face.uv {
                    low = low.min(uv[0]);
                    high = high.max(uv[0]);
                }
            }
            high - low
        };
        assert!((span(&one) - 4.0).abs() < 1e-5);
        assert!((span(&two) - 2.0).abs() < 1e-5);
    }
}
