//! End-to-end tests: run the real `rustblox` binary against the bundled example place.

use std::process::{Command, Output};

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rustblox"))
}

fn example_place() -> String {
    format!("{}/../../examples/baseplate.rbxlx", env!("CARGO_MANIFEST_DIR"))
}

fn run(arguments: &[&str]) -> Output {
    binary().args(arguments).output().expect("the binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn help_is_printed_without_arguments() {
    let output = run(&[]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("Usage: rustblox"));
    assert!(text.contains("render"));
}

#[test]
fn unknown_commands_fail() {
    let output = run(&["frobnicate"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown command"), "stderr: {}", stderr);
}

#[test]
fn info_summarises_the_example_place() {
    let output = run(&["info", &example_place()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = stdout(&output);
    assert!(text.contains("XML place (.rbxlx)"), "{}", text);
    assert!(text.contains("instances"), "{}", text);
    assert!(text.contains("triangles"), "{}", text);
    assert!(text.contains("Part"), "{}", text);
    assert!(text.contains("Workspace"), "{}", text);
}

#[test]
fn tree_respects_the_depth_flag() {
    let output = run(&["tree", &example_place(), "--depth", "1"]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("Workspace"), "{}", text);
    assert!(text.contains("Baseplate"), "{}", text);
    // TowerSpinner lives two levels below the root, so --depth 1 must hide it.
    assert!(!text.contains("TowerSpinner"), "{}", text);
}

#[test]
fn props_prints_one_instance() {
    let output = run(&["props", &example_place(), "Workspace/Baseplate"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = stdout(&output);
    assert!(text.contains("Baseplate"), "{}", text);
    assert!(text.contains("size"), "{}", text);
    assert!(text.contains("Vector3(512, 20, 512)"), "{}", text);
}

#[test]
fn props_reports_a_missing_path() {
    let output = run(&["props", &example_place(), "Workspace/Nope"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no instance at"), "stderr: {}", stderr);
}

#[test]
fn render_writes_a_png() {
    let target = std::env::temp_dir().join("rustblox-cli-test.png");
    let target_text = target.to_string_lossy().into_owned();
    let output = run(&[
        "render",
        &example_place(),
        "--out",
        &target_text,
        "--width",
        "320",
        "--height",
        "180",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = std::fs::read(&target).expect("the PNG exists");
    assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    assert!(bytes.len() > 1000, "PNG looks too small: {} bytes", bytes.len());
    let _ = std::fs::remove_file(&target);
}

#[test]
fn obj_export_lists_triangles() {
    let target = std::env::temp_dir().join("rustblox-cli-test.obj");
    let target_text = target.to_string_lossy().into_owned();
    let output = run(&["obj", &example_place(), "--out", &target_text]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&target).expect("the OBJ exists");
    assert!(text.contains("v "), "{}", &text[..text.len().min(200)]);
    assert!(text.lines().any(|line| line.starts_with("f ")));
    let _ = std::fs::remove_file(&target);
}

#[test]
fn convert_round_trips_xml_to_binary_and_back() {
    let binary_place = std::env::temp_dir().join("rustblox-cli-test.rbxl");
    let xml_place = std::env::temp_dir().join("rustblox-cli-test-back.rbxlx");

    let first = run(&[
        "convert",
        &example_place(),
        "--out",
        &binary_place.to_string_lossy(),
    ]);
    assert!(
        first.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = std::fs::read(&binary_place).expect("the binary place exists");
    assert!(bytes.starts_with(b"<roblox!"));

    let second = run(&[
        "convert",
        &binary_place.to_string_lossy(),
        "--out",
        &xml_place.to_string_lossy(),
    ]);
    assert!(
        second.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let xml = std::fs::read_to_string(&xml_place).expect("the XML place exists");
    assert!(xml.contains("<roblox"));
    assert!(xml.contains("Baseplate"));

    let _ = std::fs::remove_file(&binary_place);
    let _ = std::fs::remove_file(&xml_place);
}

#[test]
fn colors_lists_the_palette() {
    let output = run(&["colors"]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("Medium stone grey"), "{}", text);
}
