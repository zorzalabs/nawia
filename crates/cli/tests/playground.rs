//! The playground must show what `nawia run` prints. The programs in
//! `playground/tests/programs` have their output and errors next to them, and
//! the browser tests compare the playground with the same files. Here the CLI
//! runs each one, with the interpreter and as WebAssembly.
//!
//! A program says its exit code on a line `// exit code: N`, or it is 0. To
//! accept new output after a change, run the tests with `UPDATE_PLAYGROUND=1`
//! and read the diff.

use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn the_cli_prints_what_the_playground_expects() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground/tests/programs");
    let mut count = 0;
    for entry in std::fs::read_dir(&folder).expect("the folder should be there") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "nwa") {
            continue;
        }
        count += 1;
        check(&path);
    }
    assert!(count >= 5, "only {count} programs");
}

fn check(path: &Path) {
    let source = std::fs::read_to_string(path).expect("the program should be readable");
    let code = source
        .lines()
        .find_map(|line| line.strip_prefix("// exit code: "))
        .map_or(0, |code| code.parse().expect("an exit code"));

    // In the playground, the file is always `main.nwa`.
    let folder = work_folder(path);
    std::fs::write(folder.join("main.nwa"), &source).expect("the copy should be written");

    let name = path.display();
    let mut first = None;
    for wasm in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_nawia"));
        command.current_dir(&folder).arg("run");
        if wasm {
            command.arg("--wasm");
        }
        let out = command
            .arg("main.nwa")
            .output()
            .expect("nawia should start");
        assert_eq!(out.status.code(), Some(code), "{name}, --wasm: {wasm}");
        let found = (
            String::from_utf8(out.stdout).expect("the output is text"),
            String::from_utf8(out.stderr).expect("the errors are text"),
        );
        match &first {
            None => first = Some(found),
            Some(first) => assert_eq!(&found, first, "{name}: --wasm prints something else"),
        }
    }
    let (stdout, stderr) = first.expect("one run");
    let _ = std::fs::remove_dir_all(&folder);

    for (text, extension) in [(stdout, "stdout"), (stderr, "stderr")] {
        let expected = path.with_extension(extension);
        if std::env::var_os("UPDATE_PLAYGROUND").is_some() {
            std::fs::write(&expected, &text).expect("the file should be written");
        }
        let wanted = std::fs::read_to_string(&expected).unwrap_or_default();
        assert_eq!(text, wanted, "{}", expected.display());
    }
}

/// A fresh folder for one program, apart from those of other test runs.
fn work_folder(path: &Path) -> PathBuf {
    let stem = path.file_stem().expect("a name").to_string_lossy();
    let folder =
        std::env::temp_dir().join(format!("nawia-playground-{}-{stem}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder should be made");
    folder
}
