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

/// Writes a file to a folder of its own, so that tests don't get in each
/// other's way.
fn file(name: &str, content: &[u8]) -> String {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("the folder should be created");
    let path = folder.join("test.nwa");
    std::fs::write(&path, content).expect("the file should be written");
    path.to_string_lossy().into_owned()
}

#[test]
fn debug_tokens_lists_tokens() {
    let out = nawia(&["debug", "tokens", &file("good", b"let x = 1\nx\n")]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let expected = "     1:1   Let                  let
     1:5   Lower                x
     1:7   Equal                =
     1:9   Int(1)               1
     2:1 \u{21b5} Lower                x
     3:1 \u{21b5} Eof
";
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn debug_tokens_reports_mistakes_without_colour() {
    let out = nawia(&[
        "debug",
        "tokens",
        &file("bad", b"let x = 1;\nlet y = 2 @\n"),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Let"));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("error[E0011]") && err.contains("\n\nerror[E0008]"),
        "{err}"
    );
    assert!(!err.contains('\x1b'), "colours are only for terminals");
}

#[test]
fn debug_ast_shows_the_tree() {
    let out = nawia(&["debug", "ast", &file("tree", b"let x = 1 + 2 * 3\n")]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let tree = String::from_utf8_lossy(&out.stdout);
    assert_eq!(tree, "(const x (+ 1 (* 2 3)))\n");

    // There is a tree even if something is wrong.
    let out = nawia(&["debug", "ast", &file("broken", b"let x = (1\nlet y = 2\n")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("(const y 2)"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error[E0103]"));
}

#[test]
fn files_that_cannot_be_read() {
    let out = nawia(&["debug", "tokens", "no/such/file.nwa"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("there is no file"));

    let out = nawia(&["debug", "tokens", &file("latin1", b"a\n\xff")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("UTF-8 text file. The first problem is on line 2")
    );
}

#[test]
fn check_accepts_a_correct_program() {
    let path = file("check_good", b"fn main() { print(\"hi\") }\n");
    let out = nawia(&["check", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

#[test]
fn check_reports_mistakes() {
    let path = file("check_bad", b"fn main() { print(1 + 2.0) }\n");
    let out = nawia(&["check", &path]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error[E0303]"));
}

#[test]
fn check_lets_warnings_pass() {
    let path = file("check_warning", b"fn main() { let x = 1 }\n");
    let out = nawia(&["check", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stderr).contains("warning[W0002]"));
}

#[test]
fn check_needs_a_file() {
    assert_eq!(nawia(&["check"]).status.code(), Some(2));
    assert_eq!(nawia(&["check", "missing.nwa"]).status.code(), Some(2));
}
