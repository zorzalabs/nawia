//! Runs every program in `examples/` and compares its output with the file next
//! to it. To accept new output after a change, run the tests with
//! `UPDATE_EXAMPLES=1` and read the diff.

use std::path::Path;
use std::process::Command;

#[test]
fn examples() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut count = 0;
    for entry in std::fs::read_dir(folder).expect("the folder should be there") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "nwa") {
            continue;
        }
        count += 1;
        let out = Command::new(env!("CARGO_BIN_EXE_nawia"))
            .arg("run")
            .arg(&path)
            .output()
            .expect("the nawia binary should start");
        let name = path.display();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && err.is_empty(), "{name}\n{err}");

        let found = String::from_utf8(out.stdout).expect("the output is text");
        let expected = path.with_extension("out");
        if std::env::var_os("UPDATE_EXAMPLES").is_some() {
            std::fs::write(&expected, &found).expect("the file should be written");
        }
        let wanted = std::fs::read_to_string(&expected).unwrap_or_default();
        assert_eq!(found, wanted, "{name}");
    }
    assert!(count >= 5, "only {count} examples");
}
