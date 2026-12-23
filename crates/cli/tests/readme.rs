//! What the documents for a first visit show has to be true. The programs of
//! the README are in `readme/`, and the README has to hold what `nawia run`
//! prints for each of them, word for word.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_readme_shows_what_nawia_prints() {
    let readme = read(&root().join("README.md"));
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/readme");
    let mut count = 0;
    for entry in std::fs::read_dir(&folder).expect("the folder should be there") {
        let path = entry.expect("a file").path();
        let file = path.file_name().expect("a name");
        let out = Command::new(env!("CARGO_BIN_EXE_nawia"))
            .current_dir(&folder)
            .arg("run")
            .arg(file)
            .output()
            .expect("nawia should start");
        let printed = [out.stdout, out.stderr].concat();
        let printed = String::from_utf8(printed).expect("the output is text");
        let block = format!("```\n{printed}```\n");
        assert!(readme.contains(&block), "{}:\n{printed}", path.display());
        count += 1;
    }
    assert!(count >= 4, "only {count} programs");
    // The one that works is shown as a whole.
    let tour = read(&folder.join("orders.nwa"));
    assert!(readme.contains(&format!("```nawia\n{tour}```\n")));
}

/// The first version in the changelog is the one that is built.
#[test]
fn the_changelog_is_about_this_version() {
    let changelog = read(&root().join("CHANGELOG.md"));
    let newest = changelog.lines().find_map(|line| line.strip_prefix("## "));
    assert_eq!(newest, Some(env!("CARGO_PKG_VERSION")));
}

/// Every link to another file of the repository leads somewhere, and so does
/// every link to a heading.
#[test]
fn links_between_the_documents_work() {
    let documents = [
        "README.md",
        "CHANGELOG.md",
        "CONTRIBUTING.md",
        "docs/SPEC.md",
        "docs/DESIGN.md",
        "docs/ERRORS.md",
        "docs/LIBRARY.md",
        "editors/vscode/README.md",
        "editors/vscode/CHANGELOG.md",
    ];
    let mut count = 0;
    for document in documents {
        let path = root().join(document);
        let text = read(&path);
        for link in links(&text) {
            if link.contains("://") {
                continue;
            }
            count += 1;
            let (file, heading) = link.split_once('#').unwrap_or((link, ""));
            let target = match file {
                "" => path.clone(),
                _ => path.parent().expect("a folder").join(file),
            };
            assert!(target.exists(), "{document} links to {link}");
            if !heading.is_empty() {
                let found = read(&target).lines().any(|line| anchor(line) == heading);
                assert!(found, "{document} links to {link}, but has no such heading");
            }
        }
    }
    assert!(count >= 20, "only {count} links");
}

/// The targets of `[text](target)`, `src="target"` and `href="target"`.
fn links(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (start, end) in [("](", ')'), ("src=\"", '"'), ("href=\"", '"')] {
        for (at, _) in text.match_indices(start) {
            let rest = &text[at + start.len()..];
            let link = &rest[..rest.find(end).unwrap_or(0)];
            // Code can look like a link too, but not like the path of a file.
            if !link.is_empty() && !link.contains([' ', '`', ',', '"']) {
                found.push(link);
            }
        }
    }
    found
}

/// What GitHub calls a heading in an address.
fn anchor(line: &str) -> String {
    let Some(title) = line.strip_prefix('#') else {
        return String::new();
    };
    (title.trim_start_matches('#').trim().to_lowercase().chars())
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}
