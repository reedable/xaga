//! Protection: where an ordinary library keeps its lock and index. Changing either
//! location changes the library storage model.

use crate::embeddings::EmbeddingsDb;
use crate::library::LibraryLocation;
use crate::library::{self, LibraryVersion};

#[tokio::test]
async fn a_local_library_keeps_its_lock_and_index_in_the_internal_directory() {
    let library = tempfile::tempdir().unwrap();
    let internal = library.path().join(".xaga");

    let lock = library::open(
        &LibraryLocation::local(library.path()),
        LibraryVersion::new(0, 37),
    )
    .unwrap()
    .expect("a new library opens for writing");
    let db = EmbeddingsDb::open_writer(&LibraryLocation::local(library.path()), &lock)
        .await
        .unwrap();
    assert!(internal.join("xaga.lock").is_file());
    assert!(internal.join("embeddings.lance").is_dir());

    drop(db);
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(library.path()), &lock).unwrap();
    assert!(!internal.join("embeddings.lance").exists());
    assert!(internal.join("xaga.lock").is_file());
}

#[test]
fn the_lock_excludes_a_second_writer_until_it_is_released() {
    let library = tempfile::tempdir().unwrap();
    let lock = library::acquire_lock(&LibraryLocation::local(library.path())).unwrap();
    assert!(library::acquire_lock(&LibraryLocation::local(library.path())).is_none());
    drop(lock);
    assert!(library::acquire_lock(&LibraryLocation::local(library.path())).is_some());
}
