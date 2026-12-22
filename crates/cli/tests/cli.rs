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
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "error: nawia doesn't know the command `dance`\n\n\
         help: run `nawia --help` to see what it can do\n"
    );
}

#[test]
fn a_misspelled_command_gets_a_guess() {
    for (word, guess) in [
        ("rnu", "run"),
        ("biuld", "build"),
        ("chek", "check"),
        ("format", "fmt"),
        ("Run", "run"),
    ] {
        let out = nawia(&[word, "a.nwa"]);
        assert_eq!(out.status.code(), Some(2));
        let expected = format!(
            "error: nawia doesn't know the command `{word}`\n\nhelp: did you mean `nawia {guess}`?\n"
        );
        assert_eq!(String::from_utf8_lossy(&out.stderr), expected);
    }
}

#[test]
fn a_file_without_a_command_gets_a_hint() {
    let out = nawia(&["hello.nwa"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "error: nawia doesn't know the command `hello.nwa`\n\n\
         help: to run this file, write `nawia run hello.nwa`\n"
    );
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
fn run_as_webassembly() {
    let source = b"fn main() {\n  var xs = [1, 2]\n  xs.push(3)\n  print(xs)\n  print(xs[5])\n}\n";
    let path = file("wasm_good", source);
    let (out, interpreted) = (nawia(&["run", "--wasm", &path]), nawia(&["run", &path]));
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "[1, 2, 3]\n");
    // Nobody can see a difference.
    assert_eq!(out.stdout, interpreted.stdout);
    assert_eq!(out.stderr, interpreted.stderr);
    assert_eq!(out.status, interpreted.status);
}

/// The engine notices that its stack is full. The message is one of Nawia.
#[test]
fn run_as_webassembly_stops_calls_that_are_nested_too_deeply() {
    let source = b"fn down(n: Int) -> Int {\n  down(n + 1) + 1\n}\n\n\
                   fn main() {\n  print(\"going down\")\n  print(down(0))\n}\n";
    let path = file("wasm_deep", source);
    let out = nawia(&["run", "--wasm", &path]);
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "going down\n");
    let wanted = format!(
        "panic: calls are nested too deeply\n\n  {path}:1:4\n\n\
         \x20 1 | fn down(n: Int) -> Int {{\n\
         \x20   |    ^^^^ the program was in this function\n\n\
         \x20 Most often this means that a function calls itself again and again. It needs\n\
         \x20 a case where it stops.\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), wanted);
}

/// The calls can also end in a function that the compiler added. The message
/// names the function of the program around it.
#[test]
fn run_as_webassembly_names_a_function_of_the_program() {
    let source = b"fn down(xs: Array<Int>, n: Int) -> Int {\n  down(xs, xs[0] + n) + 1\n}\n\n\
                   fn main() {\n  print(down([1], 0))\n}\n";
    let out = nawia(&["run", "--wasm", &file("wasm_deep_helper", source)]);
    assert_eq!(out.status.code(), Some(101));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("calls are nested too deeply"), "{err}");
    assert!(
        err.contains("1 | fn down(xs: Array<Int>, n: Int) -> Int {"),
        "{err}"
    );
}

/// The calls can end inside a closure too. The message shows its `fn`.
#[test]
fn run_as_webassembly_names_a_closure() {
    let source = b"fn main() {\n  var down = fn(n: Int) -> Int { n }\n  \
                   let again = fn(n: Int) -> Int {\n    down(n + 1) + 1\n  }\n  \
                   down = again\n  print(down(0))\n}\n";
    let path = file("wasm_deep_closure", source);
    let out = nawia(&["run", "--wasm", &path]);
    assert_eq!(out.status.code(), Some(101));
    let err = String::from_utf8_lossy(&out.stderr);
    let wanted = format!(
        "panic: calls are nested too deeply\n\n  {path}:3:15\n\n\
         \x20 3 |   let again = fn(n: Int) -> Int {{\n\
         \x20   |               ^^ the program was in this function\n\n"
    );
    assert!(err.starts_with(&wanted), "{err}");
}

/// The whole library works in a compiled program too.
#[test]
fn run_as_webassembly_knows_the_library() {
    let path = file(
        "wasm_library",
        b"fn main() { print([(-5).abs().to_float().sin().to_fixed(3), \"a b\".to_upper()]) }\n",
    );
    let out = nawia(&["run", "--wasm", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "[\"-0.959\", \"A B\"]\n"
    );
}

#[test]
fn run_needs_good_arguments() {
    let path = file("run_arguments", b"fn main() { }\n");
    for (args, message) in [
        (&["run", "--wasm"][..], "needs one file"),
        (&["run", "--wasm", &path, &path], "needs one file"),
        (&["run", "--fast", &path], "doesn't know `--fast`"),
        (&["run", &path, "--wasm"], "needs one file"),
    ] {
        let out = nawia(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(message), "{args:?}: {err}");
        assert!(err.contains("nawia run [--wasm] FILE"), "{args:?}: {err}");
    }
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

const MESSY: &[u8] = b"fn main(){print( \"hi\" )   // greet\n\n\n}\n";
const TIDY: &str = "fn main() {\n  print(\"hi\")  // greet\n}\n";

#[test]
fn fmt_tidies_a_file_where_it_is() {
    let path = file("fmt", MESSY);
    let out = nawia(&["fmt", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("formatted {path}\n")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TIDY);

    // The second time there is nothing left to do.
    let out = nawia(&["fmt", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{path} was already formatted\n")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TIDY);
}

#[test]
fn fmt_check_changes_nothing() {
    let path = file("fmt-check", MESSY);
    let out = nawia(&["fmt", "--check", &path]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("{path} is not formatted\n\nhelp: run `nawia fmt {path}`\n")
    );
    assert_eq!(std::fs::read(&path).unwrap(), MESSY);

    let path = file("fmt-check-tidy", TIDY.as_bytes());
    let out = nawia(&["fmt", "--check", &path]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

#[test]
fn fmt_leaves_a_file_with_mistakes_alone() {
    let broken = b"fn main( {\n  print(1)\n}\n";
    let path = file("fmt-broken", broken);
    let out = nawia(&["fmt", &path]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("error[E01"), "{err}");
    let end = format!(
        "\n{path} was not formatted, because it has mistakes that have to be fixed first.\n"
    );
    assert!(err.ends_with(&end), "{err}");
    assert_eq!(std::fs::read(&path).unwrap(), broken);
}

#[test]
fn fmt_goes_on_after_a_file_with_mistakes() {
    let broken = file("fmt-first", b"fn main( {}\n");
    let messy = file("fmt-second", MESSY);
    let out = nawia(&["fmt", &broken, &messy]);
    // The worst file decides.
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("formatted {messy}\n")
    );
    assert_eq!(std::fs::read_to_string(&messy).unwrap(), TIDY);
}

/// Runs `nawia` with text on its standard input.
fn nawia_with_input(args: &[&str], input: &[u8]) -> Output {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(env!("CARGO_BIN_EXE_nawia"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the nawia binary should start");
    let mut stdin = child.stdin.take().expect("the input should be open");
    stdin.write_all(input).expect("the input should be written");
    drop(stdin);
    child.wait_with_output().expect("nawia should finish")
}

#[test]
fn fmt_reads_standard_input() {
    let out = nawia_with_input(&["fmt", "-"], MESSY);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(String::from_utf8_lossy(&out.stdout), TIDY);

    let out = nawia_with_input(&["fmt", "--check", "-"], MESSY);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "the input is not formatted\n"
    );

    let out = nawia_with_input(&["fmt", "--check", "-"], TIDY.as_bytes());
    assert_eq!(out.status.code(), Some(0));

    // Mistakes are shown, and nothing half done comes out.
    let out = nawia_with_input(&["fmt", "-"], b"let = 1\n");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("<input>:1:5"), "{err}");
    assert!(err.contains("the input was not formatted"), "{err}");
}

#[test]
fn fmt_needs_good_arguments() {
    for (args, expected) in [
        (&["fmt"][..], "`fmt` needs a file"),
        (&["fmt", "--check"][..], "`fmt` needs a file"),
        (
            &["fmt", "--fast", "a.nwa"][..],
            "`fmt` doesn't know `--fast`",
        ),
        (
            &["fmt", "-", "a.nwa"][..],
            "`-` stands for standard input, so it can't come with files",
        ),
    ] {
        let out = nawia(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(expected), "{args:?}: {err}");
        assert!(err.contains("help: nawia fmt [--check] FILE..."), "{err}");
    }

    let out = nawia(&["fmt", "no-such-file.nwa"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no-such-file.nwa"));
}
