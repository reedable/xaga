//! Actual CLI process boundary: no personal library or model download.
use std::process::Command;
use xaga_core::library::{self, LibraryLocation, LibraryManifest, LibraryVersion};

fn cli(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xaga-cli"))
        .arg("--data-dir")
        .arg(dir)
        .args(args)
        .output()
        .unwrap()
}

fn application_version() -> LibraryVersion {
    LibraryVersion::new(
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
    )
}

/// Every file in the library, by path. An empty lock file is not a change.
fn files(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for item in std::fs::read_dir(folder).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(path).unwrap());
            }
        }
    }
    found
}

#[test]
fn cli_leaves_a_library_that_needs_dompurify_to_the_app() {
    for minor in [18, 34, 36] {
        let dir = tempfile::tempdir().unwrap();
        let old = LibraryVersion::new(0, minor);
        drop(library::open(&LibraryLocation::local(dir.path()), old).unwrap());
        let path = library::entry_path(dir.path(), "one");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\nsummary: <script>steal()</script>\n---\n\nBody\n",
        )
        .unwrap();
        let before = files(dir.path());
        let refused = cli(dir.path(), &["library", "upgrade"]);
        assert!(!refused.status.success());
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(message.contains("Xaga app"), "{message}");
        assert_eq!(files(dir.path()), before, "0.{minor}");
        let manifest = LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(manifest.migration_target(), None);
        let info = cli(dir.path(), &["library", "info"]);
        let info = String::from_utf8(info.stdout).unwrap();
        assert!(info.contains(&format!("Library version: {old}")));
    }
}

#[test]
fn cli_upgrade_of_a_current_library_is_safe_and_excludes_other_writers() {
    let dir = tempfile::tempdir().unwrap();
    let lock = library::open(&LibraryLocation::local(dir.path()), application_version())
        .unwrap()
        .unwrap();
    let refused = cli(dir.path(), &["library", "upgrade"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("write lock"));
    drop(lock);
    let upgraded = cli(dir.path(), &["library", "upgrade"]);
    let message = String::from_utf8_lossy(&upgraded.stderr);
    assert!(upgraded.status.success(), "{message}");
}

#[test]
fn cli_prints_a_topic_as_the_user_typed_it() {
    let dir = tempfile::tempdir().unwrap();
    drop(library::open(&LibraryLocation::local(dir.path()), application_version()).unwrap());
    let path = library::topics_dir(dir.path()).join("topic.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "---\nid: topic\ntitle: Using &lt;canvas&gt; at AT&amp;T\ncreated: '2026-01-01T00:00:00Z'\nsummary: \"&amp;lt;video&amp;gt;\\nsecond line\"\n---\n\n",
    )
    .unwrap();
    let list = cli(dir.path(), &["topics", "list"]);
    let list = String::from_utf8(list.stdout).unwrap();
    assert!(list.contains("  Using <canvas> at AT&T\n"), "{list}");
    let read = cli(dir.path(), &["topics", "read", "topic"]);
    let read = String::from_utf8(read.stdout).unwrap();
    assert!(read.contains("title:   Using <canvas> at AT&T\n"), "{read}");
    assert!(read.ends_with("\n&lt;video&gt;\nsecond line"), "{read}");
}

#[test]
fn cli_refuses_browsing_and_upgrade_on_old_layout_without_creating_new_stores() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("library.yaml"), "format_version: '0.16'\n").unwrap();
    for args in [["feeds", "list"], ["library", "upgrade"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_xaga-cli"))
            .arg("--data-dir")
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
    }
    assert!(!dir.path().join("metadata").exists());
    assert!(!dir.path().join(".xaga").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("library.yaml")).unwrap(),
        "format_version: '0.16'\n"
    );
}
