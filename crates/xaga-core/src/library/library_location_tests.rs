//! A library whose lock and index are kept apart from its files.

use crate::embeddings::{BuildStage, EmbeddingsDb};
use crate::library::{self, LibraryLocation, LibraryVersion};

#[test]
fn a_local_location_keeps_its_internal_directory_in_the_library() {
    let library = tempfile::tempdir().unwrap();
    let location = LibraryLocation::local(library.path());
    assert_eq!(location.root(), library.path());
    assert_eq!(location.internal_dir(), library.path().join(".xaga"));
}

#[tokio::test]
async fn a_separate_internal_directory_holds_every_lock_and_index_file() {
    let library = tempfile::tempdir().unwrap();
    let internal = tempfile::tempdir().unwrap();
    let location = LibraryLocation::with_internal_dir(library.path(), internal.path());

    let lock = library::open(&location, LibraryVersion::new(0, 37))
        .unwrap()
        .expect("a new library opens for writing");
    let db = EmbeddingsDb::open_writer(&location, &lock).await.unwrap();
    BuildStage::Rows.save(&location);
    assert!(internal.path().join("xaga.lock").is_file());
    assert!(internal.path().join("embeddings.lance").is_dir());
    assert!(internal.path().join("embeddings.building").is_file());
    assert!(library.path().join("metadata/library.yaml").is_file());
    assert!(!library.path().join(".xaga").exists());

    drop(db);
    EmbeddingsDb::delete_index_directory(&location, &lock).unwrap();
    assert!(!internal.path().join("embeddings.lance").exists());
    assert!(!internal.path().join("embeddings.building").exists());
    assert!(library.path().join("metadata/library.yaml").is_file());
}

#[test]
fn the_lock_in_a_separate_internal_directory_excludes_a_second_writer() {
    let library = tempfile::tempdir().unwrap();
    let internal = tempfile::tempdir().unwrap();
    let location = LibraryLocation::with_internal_dir(library.path(), internal.path());

    let lock = library::acquire_lock(&location).unwrap();
    assert!(library::acquire_lock(&location).is_none());
    drop(lock);
    assert!(library::acquire_lock(&location).is_some());
}
