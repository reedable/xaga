//! Actual CLI process boundary: no personal library or model download.
use std::process::Command;
use xaga_core::library::{self, LibraryManifest, LibraryVersion};

#[tokio::test]
async fn cli_process_excludes_other_writers_and_matches_shared_converter() {
    let cli = tempfile::tempdir().unwrap();
    let shared = tempfile::tempdir().unwrap();
    let source = LibraryVersion::new(0, 18);
    let target = LibraryVersion::new(
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
    );
    drop(library::open(cli.path(), source).unwrap());
    drop(library::open(shared.path(), source).unwrap());
    let invoke = |operation: &str| {
        Command::new(env!("CARGO_BIN_EXE_xaga-cli"))
            .arg("--data-dir")
            .arg(cli.path())
            .args(["library", operation])
            .output()
            .unwrap()
    };
    let lock = library::acquire_lock(cli.path()).unwrap();
    let refused = invoke("upgrade");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("write lock"));
    assert_eq!(
        LibraryManifest::read(cli.path())
            .unwrap()
            .unwrap()
            .migration_target(),
        None
    );
    drop(lock);
    let result = invoke("upgrade");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let lock = library::acquire_lock(shared.path()).unwrap();
    assert!(
        library::upgrade_library(shared.path(), &lock, target, |_| {})
            .await
            .errors
            .is_empty()
    );
    assert_eq!(
        std::fs::read(cli.path().join("metadata/library.yaml")).unwrap(),
        std::fs::read(shared.path().join("metadata/library.yaml")).unwrap()
    );
    let info = invoke("info");
    assert!(info.status.success());
    let output = String::from_utf8(info.stdout).unwrap();
    assert!(output.contains(cli.path().to_str().unwrap()));
    assert!(output.contains(&format!("Library version: {target}")));
    assert!(
        invoke("upgrade").status.success(),
        "completed upgrades are safe to repeat"
    );
    assert!(library::open(cli.path(), target).unwrap().is_some());
}

#[test]
fn cli_lists_article_files_that_were_not_converted() {
    let dir = tempfile::tempdir().unwrap();
    drop(library::open(dir.path(), LibraryVersion::new(0, 34)).unwrap());
    let path = library::entry_path(dir.path(), "conflicting");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "---\nsource: https://example.org/a\nnote: Mine\ncomment: Theirs\n---\n\nBody\n",
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_xaga-cli"))
        .arg("--data-dir")
        .arg(dir.path())
        .args(["library", "upgrade"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let file = path.strip_prefix(dir.path()).unwrap().display().to_string();
    assert!(String::from_utf8(result.stdout).unwrap().contains(&file));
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
