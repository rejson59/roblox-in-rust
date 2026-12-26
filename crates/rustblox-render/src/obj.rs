//! Wavefront OBJ export, so a rendered place can be opened in Blender instead of a PNG.
//!
//! Each triangle becomes three vertices plus a face; vertices are not welded, which keeps the
//! writer trivial and the file still loads everywhere.

use crate::scene::Scene;

/// Serialises a scene as a Wavefront OBJ document.
pub fn export_obj(scene: &Scene) -> String {
    let mut output = String::new();
    output.push_str("# RustBlox scene export\n");
    output.push_str(&format!("# triangles: {}\n", scene.faces.len()));
    output.push_str(&format!("# parts: {}\n", scene.part_count));
    let bounds = scene.bounds;
    if !bounds.is_empty() {
        output.push_str(&format!(
            "# bounds: {} .. {}\n",
            bounds.min, bounds.max
        ));
    }

    for face in &scene.faces {
        for vertex in &face.vertices {
            output.push_str(&format!("v {} {} {}\n", vertex.x, vertex.y, vertex.z));
        }
    }
    for (index, face) in scene.faces.iter().enumerate() {
        let (r, g, b) = face.color.to_rgb_u8();
        output.push_str(&format!("# face {} colour {:02X}{:02X}{:02X}\n", index, r, g, b));
        let base = index * 3 + 1;
        output.push_str(&format!("f {} {} {}\n", base, base + 1, base + 2));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustblox_core::{CFrame, Color3, Instance, Vector3};

    fn scene_with_one_cube() -> Scene {
        let part = Instance::new("Part", "Cube")
            .with_property("CFrame", CFrame::from_position(Vector3::ZERO))
            .with_property("size", Vector3::splat(2.0))
            .with_property("Color3uint8", Color3::from_rgb(10, 20, 30));
        Scene::from_instance(&Instance::with_class("Workspace").with_child(part))
    }

    #[test]
    fn writes_one_vertex_triple_per_face() {
        let scene = scene_with_one_cube();
        let obj = export_obj(&scene);
        let vertices = obj.lines().filter(|line| line.starts_with("v ")).count();
        let faces = obj.lines().filter(|line| line.starts_with("f ")).count();
        assert_eq!(vertices, scene.faces.len() * 3);
        assert_eq!(faces, scene.faces.len());
        assert_eq!(faces, 12);
        assert!(obj.contains("colour 0A141E"));
    }

    #[test]
    fn face_indices_are_one_based() {
        let scene = scene_with_one_cube();
        let obj = export_obj(&scene);
        let first_face = obj.lines().find(|line| line.starts_with("f ")).unwrap();
        assert_eq!(first_face, "f 1 2 3");
    }
}
