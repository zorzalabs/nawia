//! The playground must show what `nawia run` prints. The programs in
//! `playground/tests/programs` have their output and errors next to them, and
//! the browser tests compare the playground with the same files. Here the CLI
//! runs each one, with the interpreter and as WebAssembly.
//!
//! The lessons of the tour, in `playground/src/tour`, are kept the same way:
//! each one is a program that works and the same one with a mistake. What they
//! print is in `playground/tests/tour`.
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
        let source = std::fs::read_to_string(&path).expect("the program should be readable");
        let code = source
            .lines()
            .find_map(|line| line.strip_prefix("// exit code: "))
            .map_or(0, |code| code.parse().expect("an exit code"));
        check(&path, &path, &[code]);
    }
    assert!(count >= 5, "only {count} programs");
}

#[test]
fn the_lessons_of_the_tour_work_and_their_mistakes_get_one_message() {
    let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground");
    let mut count = 0;
    for entry in std::fs::read_dir(playground.join("src/tour")).expect("the folder of the tour") {
        let path = entry.expect("a file").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        let Some(name) = name.strip_suffix(".nwa") else {
            continue;
        };
        let expected = playground.join("tests/tour").join(format!("{name}.nwa"));
        if !name.ends_with(".mistake") {
            count += 1;
            let mistake = path.with_file_name(format!("{name}.mistake.nwa"));
            assert!(mistake.exists(), "the lesson `{name}` has no mistake");
            assert_eq!(check(&path, &expected, &[0]), "", "{name}");
            let tidy = Command::new(env!("CARGO_BIN_EXE_nawia"))
                .args(["fmt", "--check"])
                .arg(&path)
                .status()
                .expect("nawia should start");
            assert!(tidy.success(), "{name} is not tidy");
            continue;
        }
        // Found by the compiler, or by a panic.
        let message = check(&path, &expected, &[2, 101]);
        let titles = message
            .lines()
            .filter(|line| line.starts_with("error[") || line.starts_with("panic:"));
        assert_eq!(titles.count(), 1, "{name}: {message}");
        assert!(message.contains("\n  help: "), "{name}: {message}");
    }
    assert!(count >= 10, "only {count} lessons");
}

/// Runs a program both ways, and compares what it prints with the files
/// `expected` with the extensions `stdout` and `stderr`. It has to end with
/// one of these exit codes. Gives back its errors.
fn check(path: &Path, expected: &Path, codes: &[i32]) -> String {
    let source = std::fs::read_to_string(path).expect("the program should be readable");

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
        let code = out.status.code().expect("an exit code");
        assert!(
            codes.contains(&code),
            "{name}, --wasm: {wasm}, exit code {code}"
        );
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

    for (text, extension) in [(&stdout, "stdout"), (&stderr, "stderr")] {
        let expected = expected.with_extension(extension);
        if std::env::var_os("UPDATE_PLAYGROUND").is_some() {
            std::fs::write(&expected, text).expect("the file should be written");
        }
        let wanted = std::fs::read_to_string(&expected).unwrap_or_default();
        assert_eq!(text, &wanted, "{}", expected.display());
    }
    stderr
}

/// A fresh folder for one program, apart from those of other test runs.
fn work_folder(path: &Path) -> PathBuf {
    let stem = path.file_stem().expect("a name").to_string_lossy();
    let folder =
        std::env::temp_dir().join(format!("nawia-playground-{}-{stem}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder should be made");
    folder
}
