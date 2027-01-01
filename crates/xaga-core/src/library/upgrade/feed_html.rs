//! Feed data was saved as the publisher sent it until capture sanitized it. This upgrade passes
//! what is already saved through DOMPurify, then corrects the rows that the index already has.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use futures::StreamExt;

use super::{
    Error, FileLock, UpgradePhase, UpgradeProgress, UpgradeReport, checkpoint, patch_string_field,
    read_bounded, write_atomic,
};
use crate::embeddings::db::{filter, rows};
use crate::persistence::feeds::preserve_created_at;
use crate::{
    atom::{self, FeedHtml, sanitize_values},
    embeddings::EmbeddingsDb,
    library, md,
    types::Kind,
};

/// How much HTML one request holds. The window that sanitizes it has 30 seconds.
const REQUEST_BYTES: usize = 1024 * 1024;

pub(super) async fn sanitize<F: Future<Output = Result<FeedHtml, String>>>(
    location: &library::LibraryLocation,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    sanitize: &impl Fn(FeedHtml) -> F,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) {
    if !report.errors.is_empty() || !super::escapes_user_text(source, target) {
        return;
    }
    if let Err(error) = sanitize_library(location, lock, sanitize, report, progress).await {
        report
            .errors
            .push(format!("Feed data: {error}; rerun library upgrade"));
    }
}

async fn sanitize_library<F: Future<Output = Result<FeedHtml, String>>>(
    location: &library::LibraryLocation,
    lock: &FileLock,
    sanitize: &impl Fn(FeedHtml) -> F,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) -> Result<(), Error> {
    let dir = location.root();
    // An absent index has no rows to correct, and recovery creates them from the files.
    let db = match library::index_path(location).is_dir() {
        true => Some(EmbeddingsDb::open_writer(location, lock).await?),
        false => None,
    };
    library::check_trash_entry_roots(dir)?;
    let trash = library::trash_dir(dir);
    let documents = library::scan_entry_documents(dir).chain(library::scan_entry_documents(&trash));
    futures::pin_mut!(documents);
    let mut batch = Batch::default();
    while let Some(document) = documents.next().await {
        let (path, selected) = document?;
        batch.read(path, selected)?;
        if batch.bytes >= REQUEST_BYTES || batch.articles.len() == rows::BULK_UPDATE_BATCH_ROWS {
            std::mem::take(&mut batch)
                .save(db.as_ref(), lock, sanitize, report)
                .await?;
            progress(UpgradeProgress::from_report(
                UpgradePhase::Converting,
                report,
            ));
        }
    }
    batch.save(db.as_ref(), lock, sanitize, report).await?;

    for path in super::files(&library::feeds_dir(dir), "atom")? {
        let path = path?;
        let changed = sanitize_feed(&path, lock, sanitize)
            .await
            .map_err(|error| format!("{}: {error}", path.display()))?;
        report.converted += usize::from(changed);
        progress(UpgradeProgress::from_report(
            UpgradePhase::Converting,
            report,
        ));
    }

    let Some(db) = db else { return Ok(()) };
    let mut topics = Texts::new();
    for path in super::files(&library::topics_dir(dir), "md")? {
        let path = path?;
        if let Ok((fields, _)) = md::parse_document(&read_bounded(&path)?) {
            topics.insert(
                crate::util::entity_id(&path),
                (fields.title, fields.summary.unwrap_or_default()),
            );
        }
    }
    correct_rows(&db, Kind::Topic, topics).await?;
    db.maintain().await?;
    Ok(())
}

/// The saved title and summary of each row to correct.
type Texts = HashMap<String, (String, String)>;

#[derive(Default)]
struct Batch {
    articles: Vec<Article>,
    annotations: Texts,
    bytes: usize,
}

struct Article {
    path: PathBuf,
    /// Whether the index holds this file, and not another one with the same ID.
    selected: bool,
    title: String,
    summary: Option<String>,
}

impl Batch {
    fn read(&mut self, path: PathBuf, selected: bool) -> Result<(), Error> {
        let fields = match md::parse_document(&read_bounded(&path)?) {
            Ok((fields, _)) => fields,
            Err(error) => {
                log::warn!("a summary was not sanitized: {}: {error}", path.display());
                return Ok(());
            }
        };
        self.bytes += fields.summary.as_ref().map_or(0, String::len);
        if selected {
            let annotations = fields.annotations.into_iter();
            self.annotations
                .extend(annotations.map(|a| (a.id, (a.title, String::new()))));
        }
        self.articles.push(Article {
            path,
            selected,
            title: fields.title,
            summary: fields.summary,
        });
        Ok(())
    }

    async fn save<F: Future<Output = Result<FeedHtml, String>>>(
        mut self,
        db: Option<&EmbeddingsDb>,
        lock: &FileLock,
        sanitize: &impl Fn(FeedHtml) -> F,
        report: &mut UpgradeReport,
    ) -> Result<(), Error> {
        let saved: Vec<Option<String>> = self.articles.iter().map(|a| a.summary.clone()).collect();
        let summaries = self.articles.iter_mut().filter_map(|a| a.summary.as_mut());
        sanitize_in_requests(vec![], summaries.collect(), sanitize).await?;
        for (article, saved) in self.articles.iter().zip(saved) {
            if let Some(summary) = &article.summary
                && article.summary != saved
            {
                write_summary(&article.path, summary, lock)
                    .map_err(|error| format!("{}: {error}", article.path.display()))?;
                report.converted += 1;
            }
        }
        let Some(db) = db else { return Ok(()) };
        let articles = self.articles.into_iter().filter(|article| article.selected);
        let articles = articles.map(|article| {
            let texts = (article.title, article.summary.unwrap_or_default());
            (crate::util::entity_id(&article.path), texts)
        });
        correct_rows(db, Kind::Entry, articles.collect()).await?;
        correct_rows(db, Kind::Annotation, self.annotations).await
    }
}

fn write_summary(path: &Path, summary: &str, lock: &FileLock) -> Result<(), Error> {
    let raw = read_bounded(path)?;
    let (prefix, document) = raw.split_at(raw.len() - raw.trim_start().len());
    let rendered = format!(
        "{prefix}{}",
        patch_string_field(document, "summary", summary)?
    );
    checkpoint(path, "feed_html")?;
    write_atomic(path, &rendered, lock)
}

/// Returns whether the file changed.
async fn sanitize_feed<F: Future<Output = Result<FeedHtml, String>>>(
    path: &Path,
    lock: &FileLock,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<bool, Error> {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err("expected a regular Feed file".into());
    }
    let saved = match atom::parse_atom(&std::fs::read_to_string(path)?) {
        Ok(saved) => saved,
        Err(error) => {
            log::warn!("a Feed was not sanitized: {}: {error}", path.display());
            return Ok(false);
        }
    };
    let mut feed = saved.clone();
    let (mut text, mut html) = (Vec::new(), Vec::new());
    for entry in &mut feed.entries {
        for author in &mut entry.authors {
            text.push(&mut author.name);
            text.extend(author.email.as_mut());
        }
        html.extend(entry.summary.as_mut().map(|summary| &mut summary.value));
        html.extend(entry.content.as_mut().and_then(|c| c.value.as_mut()));
    }
    sanitize_in_requests(text, html, sanitize).await?;
    if feed == saved {
        return Ok(false);
    }
    preserve_created_at(path, atom::feed_created_at(&saved), &mut feed)?;
    checkpoint(path, "feed_html")?;
    write_atomic(path, &String::from_utf8(atom::atom_to_xml(&feed)?)?, lock)?;
    Ok(true)
}

/// Sanitizes the values in requests that are small enough for the window's time limit.
async fn sanitize_in_requests<F: Future<Output = Result<FeedHtml, String>>>(
    text: Vec<&mut String>,
    html: Vec<&mut String>,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<(), String> {
    let values = text.into_iter().map(|value| (true, value));
    let values = values.chain(html.into_iter().map(|value| (false, value)));
    let (mut text, mut html, mut bytes) = (Vec::new(), Vec::new(), 0);
    for (is_text, value) in values {
        if bytes > 0 && bytes + value.len() > REQUEST_BYTES {
            sanitize_values(
                std::mem::take(&mut text),
                std::mem::take(&mut html),
                sanitize,
            )
            .await?;
            bytes = 0;
        }
        bytes += value.len();
        if is_text { &mut text } else { &mut html }.push(value);
    }
    if text.is_empty() && html.is_empty() {
        return Ok(());
    }
    sanitize_values(text, html, sanitize).await
}

async fn correct_rows(db: &EmbeddingsDb, kind: Kind, saved: Texts) -> Result<(), Error> {
    if saved.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = saved.keys().cloned().collect();
    let title = |id: &str, _: &str| saved[id].0.clone();
    let summary = |id: &str, _: &str| saved[id].1.clone();
    db.update_saved_text(
        filter::kind(kind).and(filter::id_in(&ids)),
        &title,
        Some(&summary),
    )
    .await?;
    Ok(())
}
