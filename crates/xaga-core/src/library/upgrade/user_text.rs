//! What the user types was saved as typed until 0.37. This upgrade escapes it, once. An escaped
//! value looks like one that the user typed, so every converted file is staged before the
//! first original is replaced, and a retry never converts a file again.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    path::{Path, PathBuf},
};

use futures::StreamExt;
use noyalib::Value;
use serde_json::Value as Json;

use super::{
    CACHE_BATCH_SIZE, Error, FileLock, UpgradePhase, UpgradeProgress, UpgradeReport, checkpoint,
    comments::{header, may_have_key, parse},
    patch_migration_fields, read_bounded, write_atomic,
};
use crate::{
    favorites::Favorites, html_text::escape_text, library, persistence::documents, smart_folders,
    tags::Tags,
};

/// Written after every converted file is staged. It stays until the upgrade is complete.
const COMPLETE: &str = "complete";
const ARTICLE_KEYS: [&str; 3] = ["comment", "tags", "annotations"];
const ANNOTATION_KEYS: [&str; 3] = ["text", "comment", "tags"];
const TOPIC_KEYS: [&str; 3] = ["title", "summary", "tags"];

pub(super) async fn escape(
    dir: &Path,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) {
    if !report.errors.is_empty() || !super::escapes_user_text(source, target) {
        return;
    }
    if let Err(error) = escape_library(dir, lock, report, progress).await {
        report
            .errors
            .push(format!("user text: {error}; rerun library upgrade"));
    }
}

/// Removes the staging folder of a completed upgrade.
pub(super) fn finish(dir: &Path) {
    if let Err(error) = remove(&library::upgrade_staging_dir(dir)) {
        log::warn!("could not remove the staging folder of the upgrade: {error}");
    }
}

fn remove(staging: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(staging) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

async fn escape_library(
    dir: &Path,
    lock: &FileLock,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) -> Result<(), Error> {
    let staging = library::upgrade_staging_dir(dir);
    let complete = staging.join(COMPLETE);
    if !complete.try_exists()? {
        remove(&staging)?;
        fs::create_dir_all(&staging)?;
        let stage = Stage {
            dir,
            staging: &staging,
            lock,
        };
        stage.articles().await?;
        stage.topics()?;
        stage.stores().await?;
        // The marker must not outlive a folder that a power failure lost.
        for path in staged(&staging)?.into_iter().filter(|path| path.is_dir()) {
            File::open(path)?.sync_all()?;
        }
        File::open(library::metadata_dir(dir))?.sync_all()?;
        checkpoint(dir, "user_text_staged")?;
        write_atomic(&complete, "", lock)?;
    }
    let mut folders = BTreeSet::new();
    for (done, path) in staged(&staging)?.into_iter().enumerate() {
        if path == complete || path.is_dir() {
            continue;
        }
        let original = dir.join(path.strip_prefix(&staging)?);
        // A file that the user deleted since it was staged stays deleted.
        if original.try_exists()? {
            checkpoint(&original, "user_text_replace")?;
            fs::rename(&path, &original)?;
            let folder = original.parent().ok_or("file has no parent directory")?;
            folders.insert(folder.to_owned());
            report.converted += 1;
        }
        if done.is_multiple_of(CACHE_BATCH_SIZE) {
            progress(UpgradeProgress::from_report(
                UpgradePhase::Converting,
                report,
            ));
        }
    }
    // The staging folder is removed only after the files are durable in their places.
    for folder in folders {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Every folder and file in the staging folder.
fn staged(staging: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = vec![staging.to_owned()];
    let mut next = 0;
    while let Some(path) = paths.get(next).cloned() {
        next += 1;
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                paths.push(entry?.path());
            }
        }
    }
    Ok(paths)
}

struct Stage<'a> {
    dir: &'a Path,
    staging: &'a Path,
    lock: &'a FileLock,
}

impl Stage<'_> {
    async fn articles(&self) -> Result<(), Error> {
        library::check_trash_entry_roots(self.dir)?;
        let trash = library::trash_dir(self.dir);
        let documents =
            library::scan_entry_documents(self.dir).chain(library::scan_entry_documents(&trash));
        futures::pin_mut!(documents);
        while let Some(document) = documents.next().await {
            self.document(&document?.0, &ARTICLE_KEYS)?;
        }
        Ok(())
    }

    fn topics(&self) -> Result<(), Error> {
        for path in super::files(&library::topics_dir(self.dir), "md")? {
            self.document(&path?, &TOPIC_KEYS)?;
        }
        Ok(())
    }

    async fn stores(&self) -> Result<(), Error> {
        if let Some(tags) = Tags::read(self.dir).await?.with_escaped_names()? {
            self.write(&library::tags_path(self.dir), &tags)?;
        }
        if let Some(favorites) = Favorites::read(self.dir).await?.with_escaped_titles()? {
            self.write(&library::favorites_path(self.dir), &favorites)?;
        }
        for (path, store) in smart_folders::with_escaped_names(self.dir).await? {
            self.write(&path, &String::from_utf8(store)?)?;
        }
        Ok(())
    }

    fn document(&self, path: &Path, keys: &[&str]) -> Result<(), Error> {
        let staged = (|| {
            if !fs::symlink_metadata(path)?.is_file() {
                return Err("expected a regular file".into());
            }
            match escape_document(&read_bounded(path)?, keys)? {
                Some(rendered) => self.write(path, &rendered),
                None => Ok(()),
            }
        })();
        staged.map_err(|error: Error| format!("{}: {error}", path.display()).into())
    }

    fn write(&self, path: &Path, rendered: &str) -> Result<(), Error> {
        checkpoint(path, "user_text_stage")?;
        let staged = self.staging.join(path.strip_prefix(self.dir)?);
        fs::create_dir_all(staged.parent().ok_or("file has no parent directory")?)?;
        write_atomic(&staged, rendered, self.lock)
    }
}

/// The document with the user's text escaped, or `None` when it has none to escape. Every
/// other byte is kept.
pub(super) fn escape_document(raw: &str, keys: &[&str]) -> Result<Option<String>, Error> {
    let Some((start, end)) = header(raw) else {
        return Ok(None);
    };
    let yaml = &raw[start..end];
    if !yaml.contains(['&', '<', '>']) || !keys.iter().any(|key| may_have_key(yaml, key)) {
        return Ok(None);
    }
    let mut expected = match parse(yaml) {
        Ok(fields) => fields,
        Err(error) => {
            // Xaga cannot read the file either, so it shows no text from it.
            log::warn!("the user's text in a file was not escaped: {error}");
            return Ok(None);
        }
    };
    let mut rendered = raw.to_owned();
    if let Some(Json::Array(annotations)) = expected.get_mut("annotations") {
        for (index, annotation) in annotations.iter_mut().enumerate() {
            for key in ANNOTATION_KEYS {
                if let Some(value) = annotation.get_mut(key)
                    && escape_value(value)
                {
                    rendered = documents::render_annotation_field(
                        &rendered,
                        index,
                        key,
                        Some(value.clone()),
                    )?;
                }
            }
        }
    }
    let mut fields: BTreeMap<String, Value> = BTreeMap::new();
    for key in keys.iter().filter(|key| **key != "annotations") {
        if let Some(value) = expected.get_mut(*key)
            && escape_value(value)
        {
            fields.insert((*key).to_owned(), noyalib::to_value(value)?);
        }
    }
    if !fields.is_empty() {
        let changed: Vec<&str> = fields.keys().map(String::as_str).collect();
        let (start, end) = header(&rendered).ok_or("missing frontmatter")?;
        let yaml = patch_migration_fields(&rendered[start..end], &fields, &changed)?;
        rendered.replace_range(start..end, yaml.trim_end_matches('\n'));
    }
    if rendered == raw {
        return Ok(None);
    }
    let (start, end) = header(&rendered).ok_or("missing frontmatter")?;
    if parse(&rendered[start..end])? != expected {
        return Err("escaping the user's text would change other content".into());
    }
    Ok(Some(rendered))
}

/// Escapes a text or a list of texts. Returns whether it changed.
fn escape_value(value: &mut Json) -> bool {
    match value {
        Json::String(text) => {
            let escaped = escape_text(text);
            let changed = escaped != *text;
            *text = escaped;
            changed
        }
        Json::Array(values) => {
            let mut changed = false;
            for value in values {
                changed |= escape_value(value);
            }
            changed
        }
        _ => false,
    }
}
