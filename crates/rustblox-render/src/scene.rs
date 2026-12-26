//! Turning an instance tree into triangles.
//!
//! Every `BasePart` is tessellated in its own local space and then placed in the world by its
//! `CFrame`; the shapes themselves live in [`crate::shapes`]. Real Roblox meshes (`MeshPart`,
//! `UnionOperation`, `SpecialMesh`) are still approximated by a box — their geometry lives in a
//! separate mesh asset and not in the place file, so a box keeps the scene readable instead of
//! empty. Everything else Studio would draw, it draws.

use crate::shapes;
use rustblox_core::{Aabb, Color3, Instance, Vector3};

/// One triangle of the scene, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// The three corners, in world space.
    pub vertices: [Vector3; 3],
    /// The albedo of the triangle, before shading and before any texture is multiplied in.
    pub color: Color3,
    /// Texture coordinates of the three corners, in tiles. Only sampled when the renderer is
    /// given a [`Texture`](crate::Texture).
    pub uv: [[f32; 2]; 3],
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
    /// How many parts of each shape ended up in the scene, keyed by `Enum.PartType` name.
    pub shape_counts: Vec<(&'static str, usize)>,
    /// How many studs one texture tile spans (Roblox's `StudsPerTileU`/`StudsPerTileV`).
    pub studs_per_tile: f32,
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
            shape_counts: Vec::new(),
            studs_per_tile: DEFAULT_STUDS_PER_TILE,
        }
    }
}

/// One texture tile covers one stud, which is Roblox's default for a `Texture`.
pub const DEFAULT_STUDS_PER_TILE: f32 = 1.0;

impl Scene {
    /// Builds a scene from an instance tree. The root itself may be a part (model files).
    pub fn from_instance(root: &Instance) -> Scene {
        Scene::from_instance_with(root, DEFAULT_STUDS_PER_TILE)
    }

    /// Builds a scene, choosing how many studs one texture tile spans.
    pub fn from_instance_with(root: &Instance, studs_per_tile: f32) -> Scene {
        let mut scene = Scene {
            bounds: Aabb::empty(),
            studs_per_tile: if studs_per_tile > 0.0 {
                studs_per_tile
            } else {
                DEFAULT_STUDS_PER_TILE
            },
            ..Scene::default()
        };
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
        let shape = instance.part_type();
        match self.shape_counts.iter_mut().find(|entry| entry.0 == shape.name()) {
            Some(entry) => entry.1 += 1,
            None => self.shape_counts.push((shape.name(), 1)),
        }
        for face in shapes::part_faces(shape, cframe, size, color, self.studs_per_tile) {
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
///
/// Texture coordinates come out at one tile per stud; use
/// [`shapes::block_faces`](crate::shapes::block_faces) to choose a tile size.
pub fn box_faces(
    cframe: rustblox_core::CFrame,
    size: Vector3,
    color: Color3,
) -> Vec<Face> {
    shapes::block_faces(cframe, size, color, DEFAULT_STUDS_PER_TILE)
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
    fn shapes_come_out_of_the_shape_property() {
        let wedge = Instance::new("Part", "Ramp")
            .with_property("CFrame", CFrame::identity())
            .with_property("size", Vector3::splat(4.0))
            .with_property("shape", rustblox_core::Value::Enum("3".into()));
        let ball = Instance::new("Part", "Ball")
            .with_property("CFrame", CFrame::identity())
            .with_property("shape", rustblox_core::Value::Enum("0".into()));
        let implied = Instance::new("WedgePart", "Implied")
            .with_property("CFrame", CFrame::identity())
            .with_property("size", Vector3::splat(4.0));
        let tree = Instance::with_class("Workspace")
            .with_child(wedge)
            .with_child(ball)
            .with_child(implied);
        let scene = Scene::from_instance(&tree);
        assert_eq!(scene.part_count, 3);
        let ball = shapes::ball_faces(CFrame::identity(), Vector3::splat(4.0), Color3::grey(1.0), 1.0).len();
        assert_eq!(scene.triangle_count(), 8 + ball + 8);
        assert_eq!(
            scene.shape_counts,
            vec![("Wedge", 2), ("Ball", 1)]
        );
        assert_eq!(
            rustblox_core::PartType::from_name("Wedge"),
            Some(rustblox_core::PartType::Wedge)
        );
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
