//! Scene-building tests against the bundled examples, with numbers taken from
//! `python3 tools/rbxref.py check examples/...`.

use rustblox_render::Scene;

fn scene_of(name: &str) -> Scene {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), name);
    let tree = rustblox_rbx::load(&path).unwrap_or_else(|error| panic!("{}: {}", path, error));
    Scene::from_instance(&tree)
}

#[test]
fn baseplate_scene_geometry() {
    let scene = scene_of("baseplate.rbxlx");
    assert_eq!(scene.part_count, 5);
    assert_eq!(scene.hidden_count, 1);
    assert_eq!(scene.skipped_count, 0);
    assert_eq!(scene.triangle_count(), 60);
    assert_eq!(scene.bounds.min, rustblox_core::Vector3::new(-256.0, -20.0, -256.0));
    assert_eq!(scene.bounds.max, rustblox_core::Vector3::new(256.0, 16.0, 256.0));
}

#[test]
fn showcase_scene_geometry() {
    let scene = scene_of("showcase.rbxlx");
    assert_eq!(scene.part_count, 17);
    assert_eq!(scene.hidden_count, 0);
    assert_eq!(scene.triangle_count(), 204);
    assert_eq!(scene.bounds.min, rustblox_core::Vector3::new(-55.0, -4.0, -55.0));
    assert_eq!(scene.bounds.max, rustblox_core::Vector3::new(55.0, 29.5, 55.0));
}

#[test]
fn renders_are_deterministic_and_non_empty() {
    let scene = scene_of("showcase.rbxlx");
    let camera = rustblox_core::Camera::framing_orbit(&scene.bounds, 40.0, 26.0, 16.0 / 9.0, 70.0);
    let options = rustblox_render::RenderOptions {
        camera,
        width: 240,
        height: 135,
        ..rustblox_render::RenderOptions::default()
    };
    let first = rustblox_render::render(&scene, &options);
    let second = rustblox_render::render(&scene, &options);
    assert_eq!(first, second);

    // The middle of the frame is inside the place, so it cannot be pure sky.
    let (r, g, b) = (first.pixel(120, 67).0 as i32, first.pixel(120, 67).1 as i32, first.pixel(120, 67).2 as i32);
    let (sky_r, sky_g, sky_b) = (first.pixel(2, 2).0 as i32, first.pixel(2, 2).1 as i32, first.pixel(2, 2).2 as i32);
    let difference = (r - sky_r).abs() + (g - sky_g).abs() + (b - sky_b).abs();
    assert!(difference > 12, "centre pixel looks like sky: {:?}", first.pixel(120, 67));
}
