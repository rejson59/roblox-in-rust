//! End-to-end tests: run the real `rustblox-client` binary in `--still` mode.
//!
//! `--still` exists for exactly this: one frame, no raw mode, no terminal, no event loop, so CI
//! and the integration tests can check that the application starts, loads a place and lays a
//! frame out to the requested size.

use std::process::{Command, Output};

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rustblox-client"))
}

fn example_place() -> String {
    format!("{}/../../examples/showcase.rbxlx", env!("CARGO_MANIFEST_DIR"))
}

fn run(arguments: &[&str]) -> Output {
    binary()
        .args(arguments)
        .env("ROBLOSECURITY", "")
        .output()
        .expect("the client runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_still_frame_fits_the_requested_size() {
    let output = run(&["--still", "--columns", "72", "--rows", "20"]);
    assert!(output.status.success());
    let text = stdout(&output);
    let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    assert_eq!(lines.len(), 20, "one frame is exactly the terminal height");
    assert!(text.contains("RustBlox"), "{}", text);
    assert!(text.contains("Browse games"), "{}", text);
}

#[test]
fn a_still_frame_of_a_place_reports_its_geometry() {
    let place = example_place();
    let output = run(&[
        "--still",
        "--place",
        &place,
        "--columns",
        "80",
        "--rows",
        "24",
    ]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("showcase"), "{}", text);
    assert!(text.contains("parts"), "{}", text);
    assert!(text.contains("triangles"), "{}", text);
    // The viewport is drawn with half blocks, whatever the place looks like.
    assert!(text.contains('▀'), "{}", text);
}

#[test]
fn every_screen_can_be_dumped() {
    for screen in ["home", "places", "games", "account", "help"] {
        let output = run(&["--still", "--screen", screen, "--columns", "64", "--rows", "18"]);
        assert!(output.status.success(), "{} failed", screen);
        let text = stdout(&output);
        assert!(text.contains("RustBlox"), "{} was empty", screen);
    }
}

#[test]
fn unknown_flags_are_rejected() {
    let output = run(&["--not-a-flag"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown flag"), "stderr: {}", stderr);
}
