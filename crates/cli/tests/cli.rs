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

#[test]
fn run_prints_the_output() {
    let path = file(
        "run_good",
        b"fn main() {\n  print(\"hi\")\n  print(1 + 2)\n}\n",
    );
    let out = nawia(&["run", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hi\n3\n");
    assert!(out.stderr.is_empty());
}

#[test]
fn run_shows_an_error_from_main() {
    let source = b"fn main() -> Result<Unit, String> {\n  print(1)\n  Err(\"no luck\")\n}\n";
    let out = nawia(&["run", &file("run_failed", source)]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "error: no luck\n");
}

#[test]
fn run_does_not_start_a_program_with_mistakes() {
    let source = b"fn main() {\n  print(1)\n  print(1 + 2.0)\n}\n";
    let out = nawia(&["run", &file("run_bad", source)]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("error[E0303]"));
}

#[test]
fn run_shows_a_panic() {
    let source = b"fn main() {\n  print(1)\n  let xs = [1, 2]\n  print(xs[2])\n}\n";
    let out = nawia(&["run", &file("run_panic", source)]);
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("panic: there is no item at index 2\n"),
        "{err}"
    );
    assert!(err.contains("test.nwa:4:9"), "{err}");
}

/// The real call stack of the real program, in whatever way it was built.
#[test]
fn run_survives_endless_recursion() {
    let source = b"fn f(n: Int) -> Int { [n].fold(0, fn(a, b) { a + f(b + 1) }) }\n\
                   fn main() { print(f(0)) }\n";
    let out = nawia(&["run", &file("run_deep", source)]);
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("calls are nested too deeply"));
}

#[test]
fn run_needs_a_file() {
    assert_eq!(nawia(&["run"]).status.code(), Some(2));
    assert_eq!(nawia(&["run", "missing.nwa"]).status.code(), Some(2));
}

#[test]
fn build_writes_a_module() {
    let path = file("build_good", b"fn main() { print(1 + 2) }\n");
    let wanted = path.replace(".nwa", ".wasm");
    let _ = std::fs::remove_file(&wanted);
    let out = nawia(&["build", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let module = std::fs::read(&wanted).expect("a file next to the program");
    assert!(module.starts_with(b"\0asm"));

    let other = path.replace("test.nwa", "other.wasm");
    assert_eq!(
        nawia(&["build", "-o", &other, &path]).status.code(),
        Some(0)
    );
    assert_eq!(std::fs::read(&other).expect("the other file"), module);
}

#[test]
fn build_says_what_is_missing() {
    let path = file("build_missing", b"fn main() { print((-5).abs()) }\n");
    // An older run of this test may have left one.
    let _ = std::fs::remove_file(path.replace(".nwa", ".wasm"));
    let out = nawia(&["build", &path]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error[E0501]"));
    assert!(!std::path::Path::new(&path.replace(".nwa", ".wasm")).exists());
}

#[test]
fn build_needs_good_arguments() {
    let path = file("build_arguments", b"fn main() { }\n");
    for (args, message) in [
        (&["build"][..], "needs one file"),
        (&["build", &path, &path], "needs one file"),
        (&["build", &path, "-o"], "`-o` needs the name of a file"),
        (&["build", &path, "-O2"], "doesn't know `-O2`"),
        (&["build", &path, "-o", &path], "would be lost"),
        (
            &["build", &path, "-o", "no/such/folder/x.wasm"],
            "can't write",
        ),
        (&["build", "missing.nwa"], "there is no file"),
    ] {
        let out = nawia(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(message), "{args:?}: {err}");
    }
    let source = std::fs::read(&path).expect("the program is still there");
    assert_eq!(source, b"fn main() { }\n");
}
