//! Runs the real `nawia` binary.

use std::process::{Command, Output};

fn nawia(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nawia"))
        .args(args)
        .output()
        .expect("the nawia binary should start")
}

#[test]
fn version_names_the_tool_and_its_version() {
    let out = nawia(&["--version"]);
    assert!(out.status.success());
    let expected = format!("nawia {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn help_is_shown_without_arguments() {
    let out = nawia(&[]);
    assert!(out.status.success());
    assert_eq!(out.stdout, nawia(&["--help"]).stdout);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Usage: nawia"));
}

#[test]
fn unknown_command_fails_and_points_to_help() {
    let out = nawia(&["dance"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`dance`") && err.contains("nawia --help"));
}
