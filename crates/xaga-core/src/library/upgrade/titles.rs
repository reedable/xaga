//! Titles, Feed names and Feed descriptions were saved without escaping until 0.36. This
//! upgrade escapes them in the files, then corrects the rows that the index already has.
use std::{collections::HashMap, path::Path};

use futures::StreamExt;

use super::{
    Error, FileLock, UpgradePhase, UpgradeProgress, UpgradeReport, checkpoint, patch_string_field,
    read_bounded, write_atomic,
};
use crate::embeddings::db::{filter, rows};
use crate::persistence::feeds::preserve_created_at;
use crate::{atom, embeddings::EmbeddingsDb, html_text::escape_html, library, md, types::Kind};

/// A saved title and, for a Feed, its saved description.
type Texts = (String, String);
type Saved = HashMap<String, Texts>;

/// What a file holds after the upgrade, and whether the upgrade changed it. `None` when Xaga
/// cannot read the file, so it shows no title from it.
type Escaped = Result<Option<(Texts, bool)>, Error>;

pub(super) async fn escape(
    dir: &Path,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) {
    let version = library::LibraryVersion::new(0, 36);
    if target < version || source.is_some_and(|source| source >= version) {
        return;
    }
    if let Err(error) = escape_library(dir, lock, report, progress).await {
        report
            .errors
            .push(format!("titles: {error}; rerun library upgrade"));
    }
}

async fn escape_library(
    dir: &Path,
    lock: &FileLock,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) -> Result<(), Error> {
    // An absent index has no rows to correct, and recovery creates them from the files.
    let db = match library::index_path(dir).is_dir() {
        true => Some(EmbeddingsDb::open_writer(dir, lock).await?),
        false => None,
    };
    library::check_trash_entry_roots(dir)?;
    let trash = library::trash_dir(dir);
    let documents = library::scan_entry_documents(dir).chain(library::scan_entry_documents(&trash));
    futures::pin_mut!(documents);
    let mut saved = Saved::new();
    while let Some(document) = documents.next().await {
        let (path, selected) = document?;
        if let Some(texts) = record(&path, escape_article(&path, lock), report)
            && selected
        {
            saved.insert(crate::util::entity_id(&path), texts);
        }
        if saved.len() == rows::BULK_UPDATE_BATCH_ROWS {
            correct_rows(db.as_ref(), Kind::Entry, &mut saved).await?;
            progress(UpgradeProgress::from_report(
                UpgradePhase::Converting,
                report,
            ));
        }
    }
    correct_rows(db.as_ref(), Kind::Entry, &mut saved).await?;

    let feeds = match std::fs::read_dir(library::feeds_dir(dir)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        feeds => Some(feeds?),
    };
    for file in feeds.into_iter().flatten() {
        let path = file?.path();
        if path.extension().is_none_or(|extension| extension != "atom") {
            continue;
        }
        if let Some(texts) = record(&path, escape_feed(&path, lock), report) {
            saved.insert(crate::util::entity_id(&path), texts);
        }
    }
    correct_rows(db.as_ref(), Kind::Feed, &mut saved).await?;

    // The user's own text is not escaped, and its rows gain only the text that filters match.
    if let Some(db) = db {
        db.update_saved_text(
            filter::kind_in(&[Kind::Annotation, Kind::Topic]),
            &|_, title| title.to_owned(),
            None,
        )
        .await?;
        db.maintain().await?;
    }
    Ok(())
}

/// Counts a changed file, and reports a failed one without holding up the others.
fn record(path: &Path, escaped: Escaped, report: &mut UpgradeReport) -> Option<Texts> {
    match escaped {
        Ok(escaped) => escaped.map(|(texts, changed)| {
            report.converted += usize::from(changed);
            texts
        }),
        Err(error) => {
            report.errors.push(format!(
                "titles: {}: {error}; rerun library upgrade",
                path.display()
            ));
            None
        }
    }
}

fn escape_article(path: &Path, lock: &FileLock) -> Escaped {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err("expected a regular article file".into());
    }
    let raw = read_bounded(path)?;
    let title = match md::parse_document(&raw) {
        Ok((fields, _)) => fields.title,
        Err(error) => {
            log::warn!("a title was not escaped: {}: {error}", path.display());
            return Ok(None);
        }
    };
    let escaped = escape_unescaped(&title);
    let changed = escaped != title;
    if changed {
        let (prefix, document) = raw.split_at(raw.len() - raw.trim_start().len());
        let rendered = format!(
            "{prefix}{}",
            patch_string_field(document, "title", &escaped)?
        );
        checkpoint(path, "title_escape")?;
        write_atomic(path, &rendered, lock)?;
    }
    Ok(Some(((escaped, String::new()), changed)))
}

fn escape_feed(path: &Path, lock: &FileLock) -> Escaped {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err("expected a regular Feed file".into());
    }
    let raw = std::fs::read_to_string(path)?;
    let saved = match atom::parse_atom(&raw) {
        Ok(saved) => saved,
        Err(error) => {
            log::warn!("a Feed was not escaped: {}: {error}", path.display());
            return Ok(None);
        }
    };
    let mut feed = saved.clone();
    let titles = feed.entries.iter_mut().map(|entry| &mut entry.title);
    for text in titles.chain([&mut feed.title]).chain(&mut feed.subtitle) {
        text.value = escape_unescaped(&text.value);
    }
    let changed = feed != saved;
    if changed {
        preserve_created_at(path, atom::feed_created_at(&saved), &mut feed)?;
        checkpoint(path, "title_escape")?;
        write_atomic(path, &String::from_utf8(atom::atom_to_xml(&feed)?)?, lock)?;
    }
    let description = feed.subtitle.map(|text| text.value).unwrap_or_default();
    Ok(Some(((feed.title.value, description), changed)))
}

async fn correct_rows(
    db: Option<&EmbeddingsDb>,
    kind: Kind,
    saved: &mut Saved,
) -> Result<(), Error> {
    let saved = std::mem::take(saved);
    let Some(db) = db else { return Ok(()) };
    if saved.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = saved.keys().cloned().collect();
    let title = |id: &str, _: &str| saved[id].0.clone();
    let description = |id: &str, _: &str| saved[id].1.clone();
    db.update_saved_text(
        filter::kind(kind).and(filter::id_in(&ids)),
        &title,
        (kind == Kind::Feed).then_some(&description as _),
    )
    .await?;
    Ok(())
}

/// Escapes what is not escaped yet. A reference that ends in `;` is, whatever its name.
fn escape_unescaped(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    let mut start = 0;
    for (at, _) in value.match_indices('&') {
        if let Some(length) = reference_length(&value[at..]) {
            escaped.push_str(&escape_html(&value[start..at]));
            escaped.push_str(&value[at..at + length]);
            start = at + length;
        }
    }
    escaped + &escape_html(&value[start..])
}

/// The length of the complete reference, such as `&lt;` or `&#8217;`, that `text` starts with.
fn reference_length(text: &str) -> Option<usize> {
    let end = text.find(';')?;
    let name = &text[1..end];
    let (digits, is_digit): (&str, fn(&char) -> bool) = match name.strip_prefix('#') {
        Some(number) => match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, char::is_ascii_hexdigit),
            None => (number, char::is_ascii_digit),
        },
        None => (name, char::is_ascii_alphanumeric),
    };
    (!digits.is_empty() && digits.chars().all(|c| is_digit(&c))).then_some(end + 1)
}
