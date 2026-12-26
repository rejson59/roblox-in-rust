//! Turning an instance tree into triangles.
//!
//! Every `BasePart` becomes an axis-aligned box in its own local space, which is then placed
//! in the world by the part's `CFrame`. Real Roblox meshes (`MeshPart`, `UnionOperation`,
//! `SpecialMesh`) are approximated by that box — the geometry is not in the place file for
//! unions and is stored as a separate mesh asset for `MeshPart`s, so a box keeps the scene
//! readable instead of empty. Wedges are boxes too; that is called out in the README.

use rustblox_core::{Aabb, CFrame, Color3, Instance, Vector3};

/// One triangle of the scene, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// The three corners, in world space.
    pub vertices: [Vector3; 3],
    /// The (already shaded-later) albedo of the triangle.
    pub color: Color3,
}

/// A flattened, renderable view of a place.
#[derive(Clone, Debug)]
pub struct Scene {
    /// All triangles, world space.
    pub faces: Vec<Face>,
    /// The bounding box of every triangle.
    pub bounds: Aabb,
    /// How many parts contributed geometry.
    pub part_count: usize,
    /// How many parts were invisible (`Transparency >= 1`) and therefore left out.
    pub hidden_count: usize,
    /// How many `BasePart`s had no `CFrame`/`size` and were skipped.
    pub skipped_count: usize,
}

/// Fallback colour for parts without a `Color`/`BrickColor` (Studio's medium stone grey).
pub const DEFAULT_PART_COLOR: (u8, u8, u8) = (163, 162, 165);

impl Default for Scene {
    fn default() -> Self {
        Scene {
            faces: Vec::new(),
            bounds: Aabb::empty(),
            part_count: 0,
            hidden_count: 0,
            skipped_count: 0,
        }
    }
}

impl Scene {
    /// Builds a scene from an instance tree. The root itself may be a part (model files).
    pub fn from_instance(root: &Instance) -> Scene {
        let mut scene = Scene { bounds: Aabb::empty(), ..Scene::default() };
        scene.add_instance(root);
        for descendant in root.descendants() {
            scene.add_instance(descendant);
        }
        scene
    }

    fn add_instance(&mut self, instance: &Instance) {
        if !instance.is_base_part() {
            return;
        }
        if instance.transparency() >= 1.0 {
            self.hidden_count += 1;
            return;
        }
        let cframe = match instance.cframe() {
            Some(cframe) => cframe,
            None => {
                self.skipped_count += 1;
                return;
            }
        };
        let size = match instance.size() {
            Some(size) => size,
            None => {
                self.skipped_count += 1;
                return;
            }
        };
        if size.x <= 0.0 || size.y <= 0.0 || size.z <= 0.0 {
            self.skipped_count += 1;
            return;
        }

        let color = match instance.color() {
            Some(color) => color,
            None => {
                let (r, g, b) = DEFAULT_PART_COLOR;
                Color3::from_rgb(r, g, b)
            }
        };

        self.part_count += 1;
        for face in box_faces(cframe, size, color) {
            for vertex in &face.vertices {
                self.bounds.expand_point(*vertex);
            }
            self.faces.push(face);
        }
    }

    /// How many triangles the scene holds.
    pub fn triangle_count(&self) -> usize {
        self.faces.len()
    }

    /// Whether the scene has anything to draw.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }
}

/// The twelve triangles of an axis-aligned box, placed by `cframe`.
pub fn box_faces(cframe: CFrame, size: Vector3, color: Color3) -> Vec<Face> {
    let half = size.abs() * 0.5;
    // Local-space corners, in the order used by `Aabb::corners`.
    let local = [
        Vector3::new(-half.x, -half.y, -half.z),
        Vector3::new(half.x, -half.y, -half.z),
        Vector3::new(-half.x, half.y, -half.z),
        Vector3::new(half.x, half.y, -half.z),
        Vector3::new(-half.x, -half.y, half.z),
        Vector3::new(half.x, -half.y, half.z),
        Vector3::new(-half.x, half.y, half.z),
        Vector3::new(half.x, half.y, half.z),
    ];
    let world: Vec<Vector3> = local.iter().map(|point| cframe.transform_point(*point)).collect();

    // Two triangles per side: -Z, +Z, -X, +X, -Y, +Y.
    const SIDES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
    ];

    let mut faces = Vec::with_capacity(12);
    for side in SIDES {
        faces.push(Face {
            vertices: [world[side[0]], world[side[1]], world[side[2]]],
            color,
        });
        faces.push(Face {
            vertices: [world[side[0]], world[side[2]], world[side[3]]],
            color,
        });
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, position: Vector3, size: Vector3, color: Color3) -> Instance {
        Instance::new("Part", name)
            .with_property("CFrame", CFrame::from_position(position))
            .with_property("size", size)
            .with_property("Color3uint8", color)
    }

    #[test]
    fn a_single_part_becomes_twelve_triangles() {
        let tree = Instance::with_class("Workspace")
            .with_child(part("Block", Vector3::ZERO, Vector3::splat(4.0), Color3::from_rgb(255, 0, 0)));
        let scene = Scene::from_instance(&tree);
        assert_eq!(scene.part_count, 1);
        assert_eq!(scene.triangle_count(), 12);
        assert_eq!(scene.bounds.min, Vector3::splat(-2.0));
        assert_eq!(scene.bounds.max, Vector3::splat(2.0));
        assert_eq!(scene.faces[0].color, Color3::from_rgb(255, 0, 0));
    }

    #[test]
    fn cframe_places_the_geometry() {
        let tree = Instance::with_class("Workspace").with_child(part(
            "Block",
            Vector3::new(0.0, 10.0, 0.0),
            Vector3::splat(2.0),
            Color3::grey(0.5),
        ));
        let scene = Scene::from_instance(&tree);
        assert_eq!(scene.bounds.center(), Vector3::new(0.0, 10.0, 0.0));
    }

    #[test]
    fn invisible_and_broken_parts_are_counted_not_drawn() {
        let invisible = part("Ghost", Vector3::ZERO, Vector3::splat(2.0), Color3::grey(1.0))
            .with_property("Transparency", 1.0_f32);
        let no_size = Instance::new("Part", "Broken").with_property("CFrame", CFrame::identity());
        let tree = Instance::with_class("Workspace").with_child(invisible).with_child(no_size);
        let scene = Scene::from_instance(&tree);
        assert_eq!(scene.hidden_count, 1);
        assert_eq!(scene.skipped_count, 1);
        assert!(scene.is_empty());
    }

    #[test]
    fn rotation_moves_the_corners() {
        let rotated = Instance::new("Part", "Tilted")
            .with_property("CFrame", CFrame::angles(0.0, 0.0, rustblox_core::radians(45.0)))
            .with_property("size", Vector3::new(4.0, 2.0, 2.0));
        let tree = Instance::with_class("Workspace").with_child(rotated);
        let scene = Scene::from_instance(&tree);
        // A 4x2 box rotated by 45 degrees around Z is about 1.41 * 3 tall.
        let height = scene.bounds.max.y - scene.bounds.min.y;
        assert!((height - 4.2426).abs() < 0.01, "height was {}", height);
    }
}
