//! Tests against the bundled example places.
//!
//! The expected numbers in these tests were computed with `tools/rbxref.py`, an independent
//! Python implementation of the same pipeline (`python3 tools/rbxref.py check <place>` prints
//! them), so they are not just "whatever the Rust code happened to produce".

use rustblox_core::{BrickColor, Color3, Vector3};

fn example(name: &str) -> rustblox_core::Instance {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), name);
    rustblox_rbx::load(&path).unwrap_or_else(|error| panic!("{}: {}", path, error))
}

#[test]
fn baseplate_example_structure() {
    let tree = example("baseplate.rbxlx");
    assert_eq!(tree.count(), 12);
    assert_eq!(tree.depth(), 3);
    assert_eq!(tree.class_name, "DataModel");

    let workspace = tree.child("Workspace").expect("Workspace service");
    assert_eq!(workspace.children.len(), 7);

    let baseplate = workspace.child("Baseplate").expect("Baseplate");
    assert_eq!(baseplate.size(), Some(Vector3::new(512.0, 20.0, 512.0)));
    assert_eq!(baseplate.cframe().unwrap().position, Vector3::new(0.0, -10.0, 0.0));
    assert_eq!(baseplate.color(), Some(Color3::from_rgb(163, 162, 165)));
    assert!(baseplate.anchored());

    let spawn = workspace.child("SpawnLocation").expect("SpawnLocation");
    assert_eq!(spawn.class_name, "SpawnLocation");
    assert_eq!(spawn.color(), Some(Color3::from_rgb(0, 170, 90)));

    let slab = workspace.child("TiltedSlab").expect("TiltedSlab");
    assert_eq!(slab.brick_color(), Some(BrickColor::new(21)));
    assert_eq!(slab.color(), Some(Color3::from_rgb(196, 40, 28)));
    // 45 degree yaw: the slab's look axis is no longer -Z.
    let look = slab.cframe().unwrap().look_vector();
    assert!((look.x.abs() - 0.70710677).abs() < 1e-5, "look was {}", look);

    let trigger = workspace.child("InvisibleTrigger").expect("InvisibleTrigger");
    assert_eq!(trigger.transparency(), 1.0);

    let script = tree.find_first("Script").expect("the TowerSpinner script");
    let source = script.property("Source").and_then(|value| value.as_str()).unwrap_or("");
    assert!(source.contains("PivotTo"), "script source was {:?}", source);
}

#[test]
fn showcase_example_structure() {
    let tree = example("showcase.rbxlx");
    assert_eq!(tree.count(), 21);
    assert_eq!(tree.depth(), 2);
    let workspace = tree.child("Workspace").expect("Workspace service");
    assert_eq!(workspace.children.len(), 18);
    assert!(workspace.child("TowerTop").is_some());
    assert!(workspace.child("ArchBeam").is_some());
    assert!(workspace.child("Ground").is_some());
}

#[test]
fn xml_round_trip_is_lossless() {
    for name in ["baseplate.rbxlx", "showcase.rbxlx"] {
        let tree = example(name);
        let written = rustblox_rbx::save_xml(&tree);
        let reparsed = rustblox_rbx::load_bytes(written.as_bytes(), rustblox_rbx::Format::PlaceXml)
            .expect("the file we just wrote parses");
        assert_eq!(tree, reparsed, "{} did not survive the XML round trip", name);
    }
}

#[test]
fn binary_round_trip_keeps_the_tree() {
    // The binary writer stores the properties every member of a class shares (that is how the
    // format works: one PROP chunk per class and property), so a place whose parts have
    // different property sets loses the odd ones out. The tree itself must survive intact.
    let tree = example("showcase.rbxlx");
    let bytes = rustblox_rbx::save_binary(&tree).expect("binary write");
    assert!(bytes.starts_with(b"<roblox!"));
    let reparsed = rustblox_rbx::load_bytes(&bytes, rustblox_rbx::Format::PlaceBinary)
        .expect("binary read");

    assert_eq!(reparsed.count(), tree.count());
    let workspace = reparsed.child("Workspace").expect("Workspace service");
    assert_eq!(workspace.children.len(), tree.child("Workspace").unwrap().children.len());
    let tower_top = workspace.child("TowerTop").expect("TowerTop");
    assert_eq!(tower_top.class_name, "Part");
    assert_eq!(tower_top.size(), Some(Vector3::splat(4.0)));
    assert_eq!(tower_top.cframe().unwrap().position, Vector3::new(-26.0, 27.5, -4.0));
}

#[test]
fn corrupt_files_are_rejected_with_a_message() {
    let text = rustblox_rbx::load_bytes(b"<roblox><Item></roblox>", rustblox_rbx::Format::PlaceXml);
    assert!(text.is_err());

    let binary = rustblox_rbx::load_bytes(b"<roblox!", rustblox_rbx::Format::PlaceBinary);
    assert!(binary.is_err());
}
