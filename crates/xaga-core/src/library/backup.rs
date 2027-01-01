use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use flate2::{Compression, write::GzEncoder};
use rustix::fs::{self as unix, Dir, FileType, Mode, OFlags, RenameFlags};
use tar::{Builder, EntryType, Header};

use super::{INTERNAL_SUBDIR, LibraryLocation, LibraryManifest, is_lock_current};
use crate::fs::FileLock;

/// Whether `folder` is the library or is inside it. A backup there would become part of the
/// library.
pub fn is_in_library(dir: &Path, folder: &Path) -> bool {
    match (dir.canonicalize(), folder.canonicalize()) {
        (Ok(dir), Ok(folder)) => folder.starts_with(dir),
        _ => false,
    }
}

/// Publish a complete backup in `folder` while the library's write lock is held.
pub fn backup_library(
    location: &LibraryLocation,
    folder: &Path,
    lock: &FileLock,
) -> io::Result<()> {
    let dir = location.root();
    if !is_lock_current(location, lock) {
        return Err(io::Error::other("The library write lock changed."));
    }
    let version = LibraryManifest::read(dir)
        .map_err(io::Error::other)?
        .and_then(|manifest| manifest.format_version())
        .ok_or_else(|| io::Error::other("The library version is unavailable."))?;
    let dir = dir.canonicalize()?;
    let mut name = dir
        .file_name()
        .ok_or_else(|| io::Error::other("The library has no directory name."))?
        .to_os_string();
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    name.push(format!("-{version}-{timestamp}"));
    write_archive(&dir, folder, Path::new(&name))
}

fn write_archive(dir: &Path, folder: &Path, name: &Path) -> io::Result<()> {
    let mut archive_name = name.as_os_str().to_os_string();
    archive_name.push(".tgz");
    let folder_handle = File::open(folder)?;
    match unix::statat(
        &folder_handle,
        &archive_name,
        unix::AtFlags::SYMLINK_NOFOLLOW,
    ) {
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "A backup with this name already exists.",
            ));
        }
        Err(rustix::io::Errno::NOENT) => {}
        Err(error) => return Err(error.into()),
    }
    let mut staged_name = archive_name.clone();
    staged_name.push(".wip");
    let file = File::from(unix::openat(
        &folder_handle,
        &staged_name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    let mut tar = Builder::new(GzEncoder::new(file, Compression::default()));
    let root = File::from(unix::open(
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let mut scratch = tempfile::tempfile_in(folder)?;
    append_directory(&mut tar, &mut scratch, &root, name, true)?;
    tar.into_inner()?.finish()?.sync_all()?;
    unix::renameat_with(
        &folder_handle,
        &staged_name,
        &folder_handle,
        &archive_name,
        RenameFlags::NOREPLACE,
    )?;
    folder_handle.sync_all()
}

fn append_directory(
    tar: &mut Builder<GzEncoder<File>>,
    scratch: &mut File,
    directory: &File,
    name: &Path,
    root: bool,
) -> io::Result<()> {
    let mut header = Header::new_gnu();
    header.set_metadata(&directory.metadata()?);
    header.set_entry_type(EntryType::Directory);
    header.set_size(0);
    tar.append_data(&mut header, name, io::empty())?;
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let component = OsStr::from_bytes(entry.file_name().to_bytes());
        if component == "." || component == ".." || (root && component == INTERNAL_SUBDIR) {
            continue;
        }
        let Ok(stat) = unix::statat(
            directory,
            entry.file_name(),
            unix::AtFlags::SYMLINK_NOFOLLOW,
        ) else {
            continue;
        };
        let kind = FileType::from_raw_mode(stat.st_mode);
        let flags = match kind {
            FileType::Directory => OFlags::DIRECTORY,
            FileType::RegularFile => OFlags::empty(),
            _ => continue,
        };
        // Open relative to the directory descriptor so swapping a directory or
        // file for a symlink cannot redirect the walk outside the library.
        let Ok(fd) = unix::openat(
            directory,
            entry.file_name(),
            flags | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) else {
            continue;
        };
        let mut file = File::from(fd);
        let child = name.join(component);
        let metadata = file.metadata()?;
        if metadata.is_dir() {
            append_directory(tar, scratch, &file, &child, false)?;
        } else if metadata.is_file() && copy_readable_file(&mut file, scratch, metadata.len())? {
            let mut header = Header::new_gnu();
            header.set_metadata(&metadata);
            tar.append_data(&mut header, child, scratch.take(metadata.len()))?;
        }
    }
    Ok(())
}

// Finish reading the source before writing a tar header. A source read can
// fail after the file opens. The reusable scratch file lets the archive skip
// that file while still treating destination write errors as backup failures.
fn copy_readable_file(source: &mut File, scratch: &mut File, size: u64) -> io::Result<bool> {
    scratch.rewind()?;
    scratch.set_len(0)?;
    let mut remaining = source.take(size);
    let mut buffer = [0; 64 * 1024];
    while remaining.limit() > 0 {
        match remaining.read(&mut buffer) {
            Ok(0) => return Ok(false),
            Ok(count) => scratch.write_all(&buffer[..count])?,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Ok(false),
        }
    }
    scratch.rewind()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use flate2::read::GzDecoder;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_folder_inside_the_library_is_recognized() {
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path().join("Library");
        let inside = dir.join("entries");
        let beside = fixture.path().join("Library backups");
        fs::create_dir_all(&inside).unwrap();
        fs::create_dir(&beside).unwrap();
        symlink(&inside, beside.join("link")).unwrap();

        assert!(is_in_library(&dir, &dir));
        assert!(is_in_library(&dir, &inside));
        assert!(is_in_library(&dir, &beside.join("link")));
        assert!(!is_in_library(&dir, &beside));
        assert!(!is_in_library(&dir, fixture.path()));
    }

    #[test]
    fn archive_has_one_root_and_skips_indexes_symlinks_and_special_files() {
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path().join("Library");
        fs::create_dir(&dir).unwrap();
        let version = super::super::LibraryVersion::new(0, 18);
        let lock = super::super::open(&LibraryLocation::local(&dir), version)
            .unwrap()
            .unwrap();
        fs::write(dir.join("article.md"), "saved content").unwrap();
        fs::write(dir.join(INTERNAL_SUBDIR).join("index"), "derived").unwrap();
        symlink("article.md", dir.join("link.md")).unwrap();
        symlink(INTERNAL_SUBDIR, dir.join("linked-dir")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("socket")).unwrap();

        let folder = tempfile::tempdir().unwrap();
        backup_library(&LibraryLocation::local(&dir), folder.path(), &lock).unwrap();

        assert_eq!(fs::read_dir(fixture.path()).unwrap().count(), 1);
        let archive = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension() == Some(OsStr::new("tgz")))
            .unwrap();
        let name = archive.file_stem().unwrap().to_str().unwrap();
        let timestamp = name.strip_prefix("Library-0.18-").unwrap();
        chrono::NaiveDateTime::parse_from_str(timestamp, "%Y%m%d_%H%M%S").unwrap();
        let mut tar = tar::Archive::new(GzDecoder::new(File::open(&archive).unwrap()));
        let mut names = Vec::new();
        for entry in tar.entries().unwrap() {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().into_owned();
            assert!(path.starts_with(name));
            if path.ends_with("article.md") {
                let mut content = String::new();
                entry.read_to_string(&mut content).unwrap();
                assert_eq!(content, "saved content");
            }
            names.push(path);
        }
        assert_eq!(names.len(), 4);
        assert!(names.contains(&Path::new(name).join("article.md")));
        assert!(names.contains(&Path::new(name).join("metadata/library.yaml")));
        assert!(!folder.path().join(format!("{name}.tgz.wip")).exists());
    }

    #[test]
    fn collisions_preserve_existing_archive_and_work_file() {
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path().join("Library");
        fs::create_dir(&dir).unwrap();
        let name = Path::new("Library-0.18-20261217_090000");
        let archive = fixture.path().join(format!("{}.tgz", name.display()));
        let staged = fixture.path().join(format!("{}.tgz.wip", name.display()));

        fs::write(&staged, "interrupted").unwrap();
        assert_eq!(
            write_archive(&dir, fixture.path(), name)
                .unwrap_err()
                .kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(&staged).unwrap(), "interrupted");
        assert!(!archive.exists());

        fs::write(&archive, "existing backup").unwrap();
        assert_eq!(
            write_archive(&dir, fixture.path(), name)
                .unwrap_err()
                .kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(&archive).unwrap(), "existing backup");
        assert_eq!(fs::read_to_string(&staged).unwrap(), "interrupted");
    }
}
