//! A first launch in an account that has never run Xaga. EasyPrivacy is installed
//! before the default library opens, and both use the same directory.
use super::*;
use xaga_core::library::{LibraryLocation, LibraryManifest, LibraryStatus, LibraryVersion};

fn version() -> LibraryVersion {
    LibraryVersion::new(0, 37)
}

/// Runs the startup steps that come before the main window, in the order of `initialize`.
fn launch(
    account: &Path,
) -> (
    Option<xaga_core::library_writer::LibraryWriter>,
    LibraryStatus,
) {
    let app = tauri::test::mock_app();
    let registry = Mutex::new(settings::AccountLock::default());
    settings::install_easyprivacy_at_startup(
        app.handle(),
        &registry,
        &account.join("settings.json"),
    )
    .unwrap();
    assert!(easyprivacy::installed(account).unwrap());
    let library = select_library_path(account.to_path_buf(), None).unwrap();
    let (writer, error) = library_writer_for_startup(&LibraryLocation::local(&library), version());
    assert!(error.is_none());
    let status = LibraryStatus::read(&library, version(), writer.is_some());
    (writer, status)
}

fn assert_writable(
    writer: &Option<xaga_core::library_writer::LibraryWriter>,
    status: &LibraryStatus,
) {
    assert!(!status.open_blocked, "the library cannot open: {status:?}");
    assert!(writer.is_some(), "the library is read-only: {status:?}");
    assert_eq!(status.read_only_cause, None);
}

#[tokio::test]
async fn first_launch_opens_a_writable_default_library() {
    let directory = tempfile::tempdir().unwrap();
    let account = directory.path().join("xaga");

    let (writer, status) = launch(&account);
    assert_writable(&writer, &status);
    let manifest = LibraryManifest::read(&account).unwrap().unwrap();
    assert!(manifest.matches_version(version()));
}

/// An earlier version left these files behind when it refused the library.
#[tokio::test]
async fn an_account_that_was_refused_before_opens_a_writable_default_library() {
    let directory = tempfile::tempdir().unwrap();
    let account = directory.path().join("xaga");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::write(account.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
    std::fs::write(account.join("easyprivacy.txt"), "installed list").unwrap();
    std::fs::write(account.join("easyprivacy.json"), "{}").unwrap();

    let (writer, status) = launch(&account);
    assert_writable(&writer, &status);
    assert_eq!(
        std::fs::read_to_string(account.join("settings.json")).unwrap(),
        r#"{"theme":"dark"}"#
    );
    assert_eq!(
        std::fs::read_to_string(account.join("easyprivacy.txt")).unwrap(),
        "installed list"
    );
}

/// Protection: content without a version is never taken over as a new library.
#[tokio::test]
async fn a_default_directory_with_unversioned_content_is_still_refused() {
    let directory = tempfile::tempdir().unwrap();
    let account = directory.path().join("xaga");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::write(account.join("article.md"), "saved before").unwrap();

    let (writer, status) = launch(&account);
    assert!(writer.is_none());
    assert!(status.open_blocked);
    assert!(LibraryManifest::read(&account).unwrap().is_none());
    assert_eq!(
        std::fs::read_to_string(account.join("article.md")).unwrap(),
        "saved before"
    );
}
