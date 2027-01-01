use std::collections::HashSet;
use std::sync::Arc;

use sha2::Digest;

use super::db::EmbeddingEntry;
use super::model::Embedder;
use super::row::{checksum, entry_embed_text, feed_dates_match, feed_embed_text, topic_embed_text};
use super::{EmbeddingsDb, EmbeddingsError};
use crate::domain::Knowable;
use crate::html_text::html_to_text;
use crate::types::{Annotation, Article, Entry, Feed, Kind, ListEntity, Topic};

/// Compares old and new state; sends the entry to the appropriate channels
/// when reading state, color, or having a comment changes.
fn dispatch_entry_changes(
    entry: &Entry,
    old: Option<&EmbeddingEntry>,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
) {
    let old_unread = old.is_some_and(|row| row.is_unread);
    let old_color = old.map(|row| row.color.as_str()).unwrap_or("");
    let old_comment = old.is_some_and(|row| row.has_comment);
    let new_unread = entry.is_unread;
    let new_color = entry.color.as_deref().unwrap_or("");
    let new_comment = entry.has_comment.known().unwrap_or(old_comment);
    if old_unread != new_unread {
        let _ = unread_tx.send(vec![entry.clone()]);
    }
    if old_color != new_color || old_comment != new_comment {
        let _ = bookmarked_tx.send(entry.clone());
    }
}

pub(super) async fn embed(
    embedder: &Arc<Embedder>,
    title: String,
    body: String,
) -> Result<Vec<f32>, EmbeddingsError> {
    let embedder_ref = Arc::clone(embedder);
    match tokio::task::spawn_blocking(move || embedder_ref.embed(&title, &body)).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(EmbeddingsError::Model(e.to_string())),
    }
}

/// SHA-256 checksum of an annotation's embeddable content. `pub(crate)` so the recovery
/// diff can compare every annotation row's stored checksum against the `.md`.
pub(crate) fn annotation_checksum(annotation: &Annotation) -> String {
    let (title, comment) = annotation_embed_text(annotation);
    let mut h = sha2::Sha256::new();
    h.update(title.as_bytes());
    if let Some(comment) = &comment {
        h.update(b"\n\n");
        h.update(comment.as_bytes());
    }
    hex::encode(h.finalize())
}

/// The text embedded for an annotation: its highlighted text and its comment.
pub(crate) fn annotation_embed_text(annotation: &Annotation) -> (String, Option<String>) {
    (
        html_to_text(&annotation.text.join(" ")),
        annotation.comment.as_deref().map(html_to_text),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct EntrySnapshot<'a> {
    pub entry: &'a Entry,
    pub body: &'a str,
    pub annotations: &'a [Annotation],
}

impl<'a> From<&'a Article> for EntrySnapshot<'a> {
    fn from(article: &'a Article) -> Self {
        Self {
            entry: &article.meta,
            body: &article.content,
            annotations: &article.annotations,
        }
    }
}

impl<'a> From<&'a Entry> for EntrySnapshot<'a> {
    fn from(entry: &'a Entry) -> Self {
        Self {
            entry,
            body: "",
            annotations: &[],
        }
    }
}

/// Builds the LanceDB row for an annotation. `vector` is `None` while the embedding is
/// still pending (row inserted by [`reconcile_annotations`]); `Some` once `update_annotation_vectors`
/// has computed it. The legacy `topics` column is retained for cache compatibility.
///
/// Each annotation row uses the annotation's own UUID as its DB ID. The title is the
/// highlighted text; the comment (if present) is the embedding body. The `reference` column
/// holds the parent article ID; `color` holds the highlight color.
pub(crate) fn annotation_embedding_entry(
    entry: &Entry,
    annotation: &Annotation,
    topics: Vec<String>,
    vector: Option<Vec<f32>>,
) -> EmbeddingEntry {
    EmbeddingEntry {
        id: annotation.id.clone(),
        kind: Kind::Annotation,
        source: entry.url.clone(),
        title: annotation.text.join(" "),
        created_at: annotation.created_at.clone(),
        published_at: entry.published_at.clone().unwrap_or_default(),
        updated_at: entry.updated_at.clone().unwrap_or_default(),
        checksum: annotation_checksum(annotation),
        reference: entry.id.clone(),
        color: annotation.color.clone(),
        summary: String::new(),
        tags: vec![],
        topics,
        entities: vec![],
        feeds: vec![],
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: false,
        is_favorite: false,
        is_trashed: entry.is_trashed,
        vector,
    }
}

/// The live-update payload the UI consumes to add/refresh a saved annotation.
fn annotation_list_entity(entry: &Entry, annotation: &Annotation) -> ListEntity {
    ListEntity {
        is_saved: crate::saved::ANNOTATION_IS_SAVED,
        tag_ids: annotation.tag_ids.clone(),
        id: annotation.id.clone(),
        title: annotation.text.join(" "),
        created_at: annotation.created_at.clone(),
        url: entry.url.clone(),
        is_unread: false,
        is_favorite: false,
        reference: Some(entry.id.clone()),
        color: Some(annotation.color.clone()),
        published_at: None,
        updated_at: None,
    }
}

/// Fast path: reconciles annotation *rows* against `fm` **without** running the embedder, so a
/// newly added annotation is listable immediately (the vector is deferred to
/// `update_annotation_vectors`). Row insert is decoupled from embedding, mirroring entries' [`reconcile_entry`].
///
/// - Deletes rows for annotations removed from the file.
/// - Inserts new / content-changed annotations with a `None` (pending) vector.
/// - Applies a color-only change in place, preserving the existing vector.
///
/// Emits the live `annotation_tx` event for inserted/updated rows.
#[cfg(test)]
pub(crate) async fn reconcile_annotations(
    article: &Article,
    db: &EmbeddingsDb,
    annotation_tx: &flume::Sender<ListEntity>,
) -> Result<(), EmbeddingsError> {
    reconcile_annotations_with_tags(article, db, annotation_tx, None).await
}

pub(crate) async fn reconcile_annotations_with_tags(
    article: &Article,
    db: &EmbeddingsDb,
    annotation_tx: &flume::Sender<ListEntity>,
    resolved: Option<&crate::tags::AnnotationTagIds>,
) -> Result<(), EmbeddingsError> {
    reconcile_snapshot_annotations(article.into(), db, annotation_tx, resolved).await
}

async fn reconcile_snapshot_annotations(
    snapshot: EntrySnapshot<'_>,
    db: &EmbeddingsDb,
    annotation_tx: &flume::Sender<ListEntity>,
    resolved: Option<&crate::tags::AnnotationTagIds>,
) -> Result<(), EmbeddingsError> {
    let entry = snapshot.entry;
    let article_id = &entry.id;
    let existing = db.filter_annotation_meta_by_article(article_id).await?;

    let current_ids: HashSet<String> = snapshot.annotations.iter().map(|a| a.id.clone()).collect();

    let to_delete: Vec<String> = existing
        .keys()
        .filter(|id| !current_ids.contains(*id))
        .cloned()
        .collect();

    // Reuse vectors when an annotation's identity changes but its content stays the same.
    let current_checksums: HashSet<String> = snapshot
        .annotations
        .iter()
        .map(annotation_checksum)
        .collect();
    let mut carried: std::collections::HashMap<String, Option<Vec<f32>>> =
        std::collections::HashMap::new();
    for id in &to_delete {
        if let Some((stored_checksum, _, _)) = existing.get(id) {
            if current_checksums.contains(stored_checksum) && !carried.contains_key(stored_checksum)
            {
                if let Some(e) = db.find_entry_by_id(id).await? {
                    carried.insert(e.checksum.clone(), e.vector);
                }
            }
        }
    }

    if !to_delete.is_empty() {
        log::debug!(
            "reconcile_annotations: removing {} stale annotation(s) for {article_id}",
            to_delete.len()
        );
        db.delete_by_ids(&to_delete).await?;
    }

    for annotation in snapshot.annotations {
        let checksum = annotation_checksum(annotation);
        let tags = if let Some(resolved) = resolved {
            resolved.get(&annotation.id).cloned().unwrap_or_default()
        } else {
            annotation
                .tag_ids
                .as_deref()
                .map(<[String]>::to_vec)
                .or_else(|| {
                    existing
                        .get(&annotation.id)
                        .map(|(_, _, stored)| stored.clone())
                })
                .unwrap_or_default()
        };
        if existing
            .get(&annotation.id)
            .is_some_and(|(_, _, stored)| stored != &tags)
        {
            db.update_annotation_tag_ids(article_id, &annotation.id, &tags)
                .await?;
        }

        match existing.get(&annotation.id) {
            Some((stored_checksum, stored_color, _))
                if stored_checksum == &checksum && stored_color == &annotation.color =>
            {
                // Unchanged — row and vector already current.
                continue;
            }
            Some((stored_checksum, _, _)) if stored_checksum == &checksum => {
                // Color-only change: update in place, preserving the existing vector — no embed.
                if let Some(mut existing_entry) = db.find_entry_by_id(&annotation.id).await? {
                    existing_entry.color = annotation.color.clone();
                    db.upsert(existing_entry).await?;
                    if !entry.is_trashed {
                        let _ = annotation_tx.send(annotation_list_entity(entry, annotation));
                    }
                }
                continue;
            }
            _ => {}
        }

        let vector = carried.get(&checksum).cloned().flatten();
        let mut row = annotation_embedding_entry(entry, annotation, Vec::new(), vector);
        row.tags = tags;
        db.upsert(row).await?;
        if !entry.is_trashed {
            let _ = annotation_tx.send(annotation_list_entity(entry, annotation));
        }
    }

    // Record the entry's annotation membership (in the entry row's `items`) as the *final* step,
    // after the annotation rows above are written. A crash between the row writes and this leaves the
    // rows present and the membership stale, so the next recovery diff flags this entry and
    // re-reconciles it (idempotent — the rows already match the `.md`). No-op if the entry row
    // doesn't exist yet (recovery will create it).
    let member_ids: Vec<String> = snapshot.annotations.iter().map(|a| a.id.clone()).collect();
    if let Some(mut entry_row) = db.find_entry_by_id(article_id).await? {
        if entry_row.entities != member_ids {
            entry_row.entities = member_ids;
            db.upsert(entry_row).await?;
        }
    }

    Ok(())
}

/// Completes pending vectors only for annotation rows whose content still matches
/// this queued snapshot. Row reconciliation owns creation and metadata; an older
/// embedding job must not recreate deleted rows or overwrite newer content.
async fn update_annotation_vectors<F, Fut>(
    annotations: &[Annotation],
    db: &EmbeddingsDb,
    mut embed: F,
) -> Result<(), EmbeddingsError>
where
    F: FnMut(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
{
    for annotation in annotations {
        let Some(mut row) = db.find_entry_by_id(&annotation.id).await? else {
            continue;
        };
        if row.checksum != annotation_checksum(annotation) || row.vector.is_some() {
            continue;
        }

        log::debug!(
            "update_annotation_vectors: embedding annotation {}",
            annotation.id
        );
        let (title, comment) = annotation_embed_text(annotation);
        let vector = embed(title, comment.unwrap_or_default()).await?;
        row.vector = Some(vector);
        db.upsert(row).await?;
    }

    Ok(())
}

/// Carries forward relationships maintained by reconciliation and any vector that
/// still represents the replacement row's content.
fn preserve_indexed_fields(row: &mut EmbeddingEntry, existing: Option<&EmbeddingEntry>) {
    if let Some(existing) = existing {
        row.topics.clone_from(&existing.topics);
        row.entities.clone_from(&existing.entities);
        row.feeds.clone_from(&existing.feeds);
        if existing.checksum == row.checksum {
            row.vector.clone_from(&existing.vector);
        }
    }
}

/// Fast path (entry): reconciles the row's metadata, tags, and denormalized state with the
/// carried `Article` *without* running the embedder. The vector is preserved when the content is
/// unchanged, or left `None` (pending) when the row is new or its content changed. Annotation rows
/// are reconciled here too (also embedder-free); their vectors are filled by [`update_entry_vector`].
pub async fn reconcile_entry(
    article: &Article,
    db: &EmbeddingsDb,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
    annotation_tx: &flume::Sender<ListEntity>,
) -> Result<(), EmbeddingsError> {
    reconcile_entry_with_tag_changes(
        article,
        db,
        unread_tx,
        bookmarked_tx,
        annotation_tx,
        None,
        None,
        None,
    )
    .await
}

pub(crate) async fn reconcile_entry_with_tag_changes(
    article: &Article,
    db: &EmbeddingsDb,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
    annotation_tx: &flume::Sender<ListEntity>,
    tag_changes: Option<&std::collections::HashMap<String, bool>>,
    resolved_tags: Option<&[String]>,
    annotation_tag_ids: Option<&crate::tags::AnnotationTagIds>,
) -> Result<(), EmbeddingsError> {
    reconcile_snapshot(
        article.into(),
        db,
        unread_tx,
        bookmarked_tx,
        annotation_tx,
        tag_changes,
        resolved_tags,
        annotation_tag_ids,
    )
    .await
}

pub(crate) async fn reconcile_snapshot(
    snapshot: EntrySnapshot<'_>,
    db: &EmbeddingsDb,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
    annotation_tx: &flume::Sender<ListEntity>,
    tag_changes: Option<&std::collections::HashMap<String, bool>>,
    resolved_tags: Option<&[String]>,
    annotation_tag_ids: Option<&crate::tags::AnnotationTagIds>,
) -> Result<(), EmbeddingsError> {
    let id = snapshot.entry.id.clone();

    let existing = db.find_entry_by_id(&id).await?;
    let tags = if let Some(ids) = resolved_tags {
        ids.to_vec()
    } else {
        snapshot_tag_ids(&snapshot.entry, existing.as_ref())
    };
    if let Some(row) = changed_entry_row(snapshot, existing.as_ref(), tags, tag_changes) {
        db.upsert(row).await?;
        if !snapshot.entry.is_trashed {
            dispatch_entry_changes(&snapshot.entry, existing.as_ref(), unread_tx, bookmarked_tx);
        }
    }

    reconcile_entry_annotations(
        snapshot,
        existing.as_ref(),
        db,
        annotation_tx,
        annotation_tag_ids,
    )
    .await
}

fn snapshot_tag_ids(entry: &Entry, existing: Option<&EmbeddingEntry>) -> Vec<String> {
    entry
        .tag_ids
        .as_deref()
        .map(<[String]>::to_vec)
        .or_else(|| existing.map(|row| row.tags.clone()))
        .unwrap_or_default()
}

/// The row to write for `article`, or `None` when nothing the row stores changed.
fn changed_entry_row(
    snapshot: EntrySnapshot<'_>,
    existing: Option<&EmbeddingEntry>,
    tags: Vec<String>,
    tag_changes: Option<&std::collections::HashMap<String, bool>>,
) -> Option<EmbeddingEntry> {
    let mut row = EmbeddingEntry::from_entry(snapshot.entry, snapshot.body, None, tags);
    if let Some(existing) = existing {
        if snapshot.entry.has_comment == Knowable::Unknown {
            row.has_comment = existing.has_comment;
        }
        if snapshot.entry.imported_at == Knowable::Unknown {
            row.imported_at.clone_from(&existing.imported_at);
        }
    }
    if let Some(changes) = tag_changes {
        for (id, assigned) in changes {
            row.tags.retain(|existing| existing != id);
            if *assigned {
                row.tags.push(id.clone());
            }
        }
    }

    let changed = match existing {
        None => true,
        Some(e) => {
            e.checksum != row.checksum
                || e.tags != row.tags
                || e.color != row.color
                || e.imported_at != row.imported_at
                || e.is_unread != row.is_unread
                || e.summary != row.summary
                || e.is_favorite != row.is_favorite
                || e.is_trashed != row.is_trashed
                || e.has_comment != row.has_comment
        }
    };
    if !changed {
        return None;
    }
    preserve_indexed_fields(&mut row, existing);
    Some(row)
}

// Matching membership alone does not prove matching annotation content (e.g.
// a comment edited outside the app). Reconcile rows before queuing vector work;
// vector completion must never own creation or restore an older snapshot.
async fn reconcile_entry_annotations(
    snapshot: EntrySnapshot<'_>,
    existing: Option<&EmbeddingEntry>,
    db: &EmbeddingsDb,
    annotation_tx: &flume::Sender<ListEntity>,
    annotation_tag_ids: Option<&crate::tags::AnnotationTagIds>,
) -> Result<(), EmbeddingsError> {
    if !snapshot.annotations.is_empty() || existing.is_some_and(|row| !row.entities.is_empty()) {
        reconcile_snapshot_annotations(snapshot, db, annotation_tx, annotation_tag_ids).await?;
    }
    Ok(())
}

/// Batch form of [`reconcile_entry`] for upserts whose tag identities are already
/// resolved. Changed rows are written together; if that fails, each is written on
/// its own so one failure does not discard the others. A later upsert of the same
/// Entry replaces an earlier one. Returns whether every Entry was written.
pub(crate) async fn reconcile_entries(
    upserts: &[EntrySnapshot<'_>],
    db: &EmbeddingsDb,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
    annotation_tx: &flume::Sender<ListEntity>,
) -> Result<bool, EmbeddingsError> {
    let latest: std::collections::HashMap<&str, EntrySnapshot<'_>> = upserts
        .iter()
        .map(|upsert| (upsert.entry.id.as_str(), *upsert))
        .collect();
    let ids: Vec<String> = latest.keys().map(|id| id.to_string()).collect();
    let existing = db.entries_by_id(&ids).await?;

    let build_rows = || -> Vec<EmbeddingEntry> {
        latest
            .iter()
            .filter_map(|(id, upsert)| {
                changed_entry_row(
                    *upsert,
                    existing.get(*id),
                    snapshot_tag_ids(upsert.entry, existing.get(*id)),
                    None,
                )
            })
            .collect()
    };
    let rows = build_rows();
    let changed: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    let changed_ids: Vec<String> = changed.iter().cloned().collect();

    // Delete before insert, as `upsert` does, so duplicate rows are not retained.
    let batch = async {
        db.delete_by_ids(&changed_ids).await?;
        db.create_batch(rows).await
    };
    let mut failed = HashSet::new();
    if let Err(error) = batch.await {
        log::warn!("batched upsert failed, writing rows individually: {error}");
        for row in build_rows() {
            let id = row.id.clone();
            if let Err(error) = db.upsert(row).await {
                log::error!("upsert_entry failed: {error}");
                failed.insert(id);
            }
        }
    }

    let mut complete = failed.is_empty();
    for (id, upsert) in latest {
        if failed.contains(id) {
            continue;
        }
        let existing = existing.get(id);
        if changed.contains(id) && !upsert.entry.is_trashed {
            dispatch_entry_changes(upsert.entry, existing, unread_tx, bookmarked_tx);
        }
        if let Err(error) =
            reconcile_entry_annotations(upsert, existing, db, annotation_tx, None).await
        {
            log::error!("reconcile_annotations failed: {error}");
            complete = false;
        }
    }
    Ok(complete)
}

/// Copies the reading state, color and import date of saved Entries to their existing rows,
/// with one commit per distinct value. Entries without a row are skipped.
pub(crate) async fn update_entry_states(
    db: &EmbeddingsDb,
    saved: Vec<Entry>,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
) -> Result<(), EmbeddingsError> {
    let ids: Vec<String> = saved.iter().map(|entry| entry.id.clone()).collect();
    let indexed: std::collections::HashMap<String, Entry> = db
        .list_entries_by_ids(&ids)
        .await?
        .into_iter()
        .map(|entry| (entry.id.clone(), entry))
        .collect();

    let mut unread: std::collections::HashMap<bool, Vec<Entry>> = Default::default();
    let mut colors: std::collections::HashMap<String, Vec<Entry>> = Default::default();
    let import_dates = db.import_dates(Some(&ids)).await?;
    let mut imports: std::collections::HashMap<String, Vec<String>> = Default::default();
    for mut entry in saved {
        let Some(row) = indexed.get(&entry.id) else {
            continue;
        };
        entry.is_favorite = row.is_favorite;
        entry.tags = crate::domain::TagValues::Unknown;
        let color = entry.color.clone().unwrap_or_default();
        if row.color.clone().unwrap_or_default() != color {
            colors.entry(color).or_default().push(entry.clone());
        }
        // The index holds an empty date for an Entry that is not imported.
        if let Knowable::Known(imported_at) = &entry.imported_at
            && let imported_at = imported_at.clone().unwrap_or_default()
            && import_dates.get(&entry.id).cloned().unwrap_or_default() != imported_at
        {
            let ids = imports.entry(imported_at).or_default();
            ids.push(entry.id.clone());
        }
        if row.is_unread != entry.is_unread {
            unread.entry(entry.is_unread).or_default().push(entry);
        }
    }

    // A failed commit must not discard the others.
    let ids = |entries: &[Entry]| -> Vec<String> { entries.iter().map(|e| e.id.clone()).collect() };
    let mut result = Ok(());
    for (imported_at, ids) in imports {
        if let Err(error) = db.update_import_date_batch(&ids, &imported_at).await {
            result = Err(error);
        }
    }
    for (is_unread, entries) in unread {
        match db.update_unread_batch(&ids(&entries), is_unread).await {
            Ok(()) => {
                let _ = unread_tx.send(entries);
            }
            Err(error) => result = Err(error),
        }
    }
    for (color, entries) in colors {
        match db.update_color_batch(&ids(&entries), &color).await {
            Ok(()) => entries.into_iter().for_each(|entry| {
                let _ = bookmarked_tx.send(entry);
            }),
            Err(error) => result = Err(error),
        }
    }
    result
}

/// Fast path (topic): upserts the topic's row from the carried `Topic` (embedder-free).
pub async fn upsert_topic_row(topic: &Topic, db: &EmbeddingsDb) -> Result<(), EmbeddingsError> {
    let existing = db.find_entry_by_id(&topic.id).await?;
    let mut row = EmbeddingEntry::from_topic(topic, None);

    let changed = match &existing {
        None => true,
        Some(e) => {
            e.checksum != row.checksum
                || e.tags != row.tags
                || e.summary != row.summary
                || e.is_favorite != row.is_favorite
        }
    };

    if changed {
        preserve_indexed_fields(&mut row, existing.as_ref());
        db.upsert(row).await?;
    }

    Ok(())
}

/// Whether the row has no vector and its content is still the input to embed.
fn awaits_vector(row: &EmbeddingEntry, input_checksum: impl FnOnce() -> String) -> bool {
    row.vector.is_none() && row.checksum == input_checksum()
}

/// Slow path (entry): embeds the entry and updates its row when the vector is pending,
/// then fills any pending annotation vectors. Runs the embedder.
pub(crate) async fn update_entry_vector(
    article: &Article,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
    should_embed_entry: bool,
) -> Result<(), EmbeddingsError> {
    update_entry_vector_with(article, db, should_embed_entry, |title, body| {
        embed(embedder, title, body)
    })
    .await
}

async fn update_entry_vector_with<F, Fut>(
    article: &Article,
    db: &EmbeddingsDb,
    should_embed_entry: bool,
    embed: F,
) -> Result<(), EmbeddingsError>
where
    F: FnMut(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
{
    update_snapshot_vectors_with(article.into(), db, should_embed_entry, embed).await
}

pub(crate) async fn update_snapshot_vectors(
    snapshot: EntrySnapshot<'_>,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
    should_embed_entry: bool,
) -> Result<(), EmbeddingsError> {
    update_snapshot_vectors_with(snapshot, db, should_embed_entry, |title, body| {
        embed(embedder, title, body)
    })
    .await
}

async fn update_snapshot_vectors_with<F, Fut>(
    snapshot: EntrySnapshot<'_>,
    db: &EmbeddingsDb,
    should_embed_entry: bool,
    mut embed: F,
) -> Result<(), EmbeddingsError>
where
    F: FnMut(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
{
    // The row may have been deleted or given newer content since this snapshot was
    // queued. Only a pending row that still matches it receives the vector.
    if should_embed_entry && let Some(mut row) = db.find_entry_by_id(&snapshot.entry.id).await? {
        let title = snapshot.entry.title_text();
        let text = entry_embed_text(snapshot.entry, snapshot.body);
        if awaits_vector(&row, || checksum(&title, &text)) {
            log::debug!(
                "update_entry_vector: embedding id={} title={:?}",
                row.id,
                title
            );
            row.vector = Some(embed(title, text.into_owned()).await?);
            db.upsert(row).await?;
        }
    }

    // Fill pending annotation vectors only where the row still matches this snapshot.
    // Reconciliation owns row creation and deletion, including during recovery.
    update_annotation_vectors(snapshot.annotations, db, embed).await?;

    Ok(())
}

/// Slow path (topic): embeds the topic and updates its row when the vector is pending.
/// Returns false, writing nothing, when the row is missing or holds other content.
pub async fn update_topic_vector(
    topic: &Topic,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
) -> Result<bool, EmbeddingsError> {
    update_topic_vector_with(topic, db, |title, body| embed(embedder, title, body)).await
}

async fn update_topic_vector_with<F, Fut>(
    topic: &Topic,
    db: &EmbeddingsDb,
    embed: F,
) -> Result<bool, EmbeddingsError>
where
    F: FnOnce(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
{
    let Some(mut row) = db.find_entry_by_id(&topic.id).await? else {
        return Ok(false);
    };
    let (title, text) = (topic.title_text(), topic_embed_text(topic));
    let input_checksum = checksum(&title, &text);
    if row.checksum != input_checksum {
        return Ok(false);
    }
    if awaits_vector(&row, || input_checksum) {
        log::debug!(
            "update_topic_vector: embedding id={} title={:?}",
            topic.id,
            title
        );
        row.vector = Some(embed(title, text).await?);
        db.upsert(row).await?;
    }
    Ok(true)
}

/// Builds an `Entry` (the UI-facing shape) from a cached row, for change-event emission.
fn entry_from_row(row: &EmbeddingEntry) -> Entry {
    let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
    Entry {
        resource_reference: Default::default(),
        imported_at: Knowable::Known(opt(&row.imported_at)),
        tag_ids: crate::domain::TagValues::Known(row.tags.clone()),
        is_trashed: row.is_trashed,
        has_comment: Knowable::Known(row.has_comment),
        has_annotations: Knowable::Known(!row.entities.is_empty()),
        tags: crate::domain::TagValues::Unknown,
        id: row.id.clone(),
        url: row.source.clone(),
        title: row.title.clone(),
        created_at: row.created_at.clone(),
        published_at: opt(&row.published_at),
        updated_at: opt(&row.updated_at),
        summary: opt(&row.summary),
        is_unread: row.is_unread,

        is_favorite: row.is_favorite,
        color: opt(&row.color),
    }
}

/// Write-through state update for a `UpdateState` job: applies the carried value(s) directly
/// to the cached row's reading state, color, and derived favorite columns and emits the UI change event,
/// without reading the `.md`. `find_entry_by_id` is still required because `upsert` replaces the
/// whole row (preserving vector/topics/items/content). A `None` field is left unchanged; a
/// missing row returns false without writing.
pub(crate) async fn update_entry_state(
    db: &EmbeddingsDb,
    id: &str,
    is_unread: Option<bool>,
    color: Option<Option<String>>,
    is_favorite: Option<bool>,
    unread_tx: &flume::Sender<Vec<Entry>>,
    bookmarked_tx: &flume::Sender<Entry>,
) -> Result<bool, EmbeddingsError> {
    #[cfg(test)]
    let started = std::time::Instant::now();
    let Some(mut row) = db.find_entry_by_id(id).await? else {
        return Ok(false);
    };

    let old_unread = row.is_unread;
    let old_color = row.color.clone();

    if let Some(v) = is_unread {
        row.is_unread = v;
    }
    if let Some(value) = color {
        row.color = value.unwrap_or_default();
    }
    if let Some(v) = is_favorite {
        row.is_favorite = v;
    }

    let new_unread = row.is_unread;
    let new_color = row.color.clone();
    let entry = entry_from_row(&row);
    db.upsert(row).await?;
    #[cfg(test)]
    if std::env::var_os("XAGA_BURST_ROWS").is_some() {
        eprintln!(
            "state_commit id={id} at_ms={:.3} elapsed_ms={:.3}",
            super::service::burst_timestamp_ms(),
            started.elapsed().as_secs_f64() * 1000.0
        );
    }

    if new_unread != old_unread {
        let _ = unread_tx.send(vec![entry.clone()]);
    }
    if new_color != old_color {
        let _ = bookmarked_tx.send(entry);
    }
    Ok(true)
}

/// Records whether an article has a comment, and emits the change. An article whose
/// record is already right is not written. Returns false when it has no row.
pub(crate) async fn update_entry_comment(
    db: &EmbeddingsDb,
    id: &str,
    has_comment: bool,
    bookmarked_tx: &flume::Sender<Entry>,
) -> Result<bool, EmbeddingsError> {
    let Some(mut row) = db.find_entry_by_id(id).await? else {
        return Ok(false);
    };
    if row.has_comment != has_comment {
        row.has_comment = has_comment;
        let entry = entry_from_row(&row);
        db.update_comment_batch(&[id.to_owned()], has_comment)
            .await?;
        let _ = bookmarked_tx.send(entry);
    }
    Ok(true)
}

/// Apply the carried assignment delta without replacing content or other state.
pub(crate) async fn update_entry_tag(
    db: &EmbeddingsDb,
    change: &crate::tags::EntryTagChange,
) -> Result<bool, EmbeddingsError> {
    let Some(mut row) = db.find_entry_by_id(&change.entry_id).await? else {
        return Ok(false);
    };
    row.tags.retain(|id| id != &change.tag_id);
    if change.assigned {
        row.tags.push(change.tag_id.clone());
    }
    db.upsert(row).await?;
    Ok(true)
}

/// Upsert a Feed row without computing a vector. A change of anything but the title and
/// summary keeps the vector.
pub(crate) async fn upsert_feed_row(feed: &Feed, db: &EmbeddingsDb) -> Result<(), EmbeddingsError> {
    let mut row = EmbeddingEntry::from_feed(feed, None);
    if let Some(existing) = db.find_entry_by_id(&feed.id).await? {
        if existing.kind == Kind::Feed && existing.checksum == row.checksum {
            if existing.is_favorite == feed.is_favorite
                && existing.feed_details == row.feed_details
                && feed_dates_match(feed, &existing.created_at, &existing.updated_at)
            {
                return Ok(());
            }
            row.vector = existing.vector;
        }
    }
    db.upsert(row).await
}

/// Complete the pending vector on the Feed row written by the upsert.
pub(crate) async fn update_feed_vector(
    feed: &Feed,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
) -> Result<(), EmbeddingsError> {
    update_feed_vector_with(feed, db, |title, body| embed(embedder, title, body)).await
}

async fn update_feed_vector_with<F, Fut>(
    feed: &Feed,
    db: &EmbeddingsDb,
    embed: F,
) -> Result<(), EmbeddingsError>
where
    F: FnOnce(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
{
    let Some(mut row) = db.find_entry_by_id(&feed.id).await? else {
        return Ok(());
    };
    let (title, text) = (feed.title_text(), feed_embed_text(feed));
    if row.kind != Kind::Feed || row.vector.is_some() || row.checksum != checksum(&title, &text) {
        return Ok(());
    }
    row.vector = Some(embed(title, text).await?);
    db.upsert(row).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn entry_embedding_respects_vector_state_and_metadata_only_gate() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let entry = article(vec![annotation("annotation-1", "blue")]);
        let vector = vec![0.125; 384];

        update_entry_vector_with(&entry, &db, false, |_, _| async {
            panic!("metadata-only Entry must not be embedded");
        })
        .await
        .unwrap();
        assert!(db.find_entry_by_id(&entry.meta.id).await.unwrap().is_none());

        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&entry, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        update_entry_vector_with(&entry, &db, false, |title, _| {
            assert_eq!(title, entry.annotations[0].text.join(" "));
            std::future::ready(Ok(vector.clone()))
        })
        .await
        .unwrap();
        let pending = db.find_entry_by_id(&entry.meta.id).await.unwrap().unwrap();
        assert!(pending.vector.is_none());
        let annotation = db
            .find_entry_by_id(&entry.annotations[0].id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(annotation.vector.as_ref(), Some(&vector));

        update_entry_vector_with(&entry, &db, true, |title, _| {
            assert_eq!(title, entry.meta.title);
            std::future::ready(Ok(vector.clone()))
        })
        .await
        .unwrap();
        let row = db.find_entry_by_id(&entry.meta.id).await.unwrap().unwrap();
        assert_eq!(row.vector.as_ref(), Some(&vector));
        update_entry_vector_with(&entry, &db, true, |_, _| async {
            panic!("matching vectors must be reused");
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn queued_entry_embedding_leaves_newer_and_deleted_rows_alone() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let queued = article(vec![]);
        let mut newer = queued.clone();
        newer.meta.title = "Newer title".into();
        newer.content = "newer body".into();
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&newer, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        let mut embedded = db.find_entry_by_id(&newer.meta.id).await.unwrap().unwrap();
        embedded.vector = Some(vec![0.25; 384]);

        for row in [None, Some(embedded)] {
            if let Some(row) = row {
                db.upsert(row).await.unwrap();
            }
            let before = db.find_entry_by_id(&newer.meta.id).await.unwrap().unwrap();
            update_entry_vector_with(&queued, &db, true, |_, _| async {
                panic!("a superseded Entry snapshot must not be embedded")
            })
            .await
            .unwrap();
            let after = db.find_entry_by_id(&newer.meta.id).await.unwrap().unwrap();
            assert_eq!(after.title, "Newer title");
            assert_eq!(after.checksum, before.checksum);
            assert_eq!(after.vector, before.vector);
        }

        db.delete_by_id(&newer.meta.id).await.unwrap();
        update_entry_vector_with(&newer, &db, true, |_, _| async {
            panic!("a deleted Entry must not be embedded")
        })
        .await
        .unwrap();
        assert!(db.find_entry_by_id(&newer.meta.id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn feed_embedding_checks_kind_and_reuses_vectors_for_metadata_updates() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut feed = Feed {
            article_view: None,
            id: "feed-1".to_owned(),
            url: "https://example.com/feed".to_owned(),
            title: "Feed".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            updated_at: Some("2026-01-02T00:00:00Z".to_owned()),
            summary: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
            member_ids: Default::default(),
            file: Default::default(),
        };
        let mut wrong_kind = EmbeddingEntry::from_feed(&feed, Some(vec![0.25; 384]));
        wrong_kind.kind = Kind::Topic;
        db.upsert(wrong_kind).await.unwrap();

        let vector = vec![0.125; 384];
        upsert_feed_row(&feed, &db).await.unwrap();
        assert!(
            db.find_entry_by_id(&feed.id)
                .await
                .unwrap()
                .unwrap()
                .vector
                .is_none()
        );
        update_feed_vector_with(&feed, &db, |_, _| std::future::ready(Ok(vector.clone())))
            .await
            .unwrap();
        let row = db.find_entry_by_id(&feed.id).await.unwrap().unwrap();
        assert_eq!(row.kind, Kind::Feed);
        assert_eq!(row.vector.as_ref(), Some(&vector));

        for updated_at in ["2026-01-02T00:00:00Z", "2026-02-01T00:00:00Z"] {
            feed.is_favorite = true;
            feed.updated_at = Some(updated_at.to_owned());
            upsert_feed_row(&feed, &db).await.unwrap();
            update_feed_vector_with(&feed, &db, |_, _| async {
                panic!("Feed metadata must not invalidate the vector");
            })
            .await
            .unwrap();
            let row = db.find_entry_by_id(&feed.id).await.unwrap().unwrap();
            assert_eq!(row.is_favorite, feed.is_favorite);
            assert_eq!(row.updated_at, updated_at);
            assert_eq!(row.vector.as_ref(), Some(&vector));
        }

        // A description that is added, changed, or cleared needs a new vector.
        for (value, summary) in [(0.5, Some("First")), (0.25, Some("Second")), (0.75, None)] {
            feed.summary = summary.map(str::to_owned);
            upsert_feed_row(&feed, &db).await.unwrap();
            let expected = vec![value; 384];
            update_feed_vector_with(&feed, &db, |title, body| {
                assert_eq!((title, body), ("Feed".into(), summary.unwrap_or("").into()));
                std::future::ready(Ok(expected.clone()))
            })
            .await
            .unwrap();
            let row = db.find_entry_by_id(&feed.id).await.unwrap().unwrap();
            assert_eq!(row.vector, Some(expected));
        }
    }

    fn annotation(id: &str, color: &str) -> Annotation {
        Annotation {
            tag_ids: Default::default(),
            tags: vec![],
            id: id.to_string(),
            title: "highlighted".to_string(),
            reference: "article-1".to_string(),
            text: vec!["highlighted".to_string()],
            occurrence: vec![0],
            color: color.to_string(),
            comment: Some("a comment".to_string()),
            created_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    fn article(annotations: Vec<Annotation>) -> Article {
        Article {
            comment: None,
            meta: Entry {
                resource_reference: Default::default(),
                imported_at: Default::default(),
                tag_ids: Default::default(),
                is_trashed: false,
                has_comment: Default::default(),
                has_annotations: Default::default(),
                tags: crate::domain::TagValues::Unknown,
                id: "article-1".to_string(),
                url: "https://example.com/a".to_string(),
                title: "Title".to_string(),
                created_at: "2026-01-01T00:00:00Z".to_string(),
                published_at: None,
                updated_at: None,
                summary: None,
                is_unread: false,
                is_favorite: false,
                color: None,
            },
            content: "body".to_string(),
            annotations,
            favicon: None,
        }
    }

    #[tokio::test]
    async fn entry_reconciliation_retains_indexed_fields_and_invalidates_stale_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut source = article(vec![]);
        let (unread, unread_changes) = flume::unbounded();
        let (bookmarked, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        let id = source.meta.id.clone();

        reconcile_entry(&source, &db, &unread, &bookmarked, &annotations)
            .await
            .unwrap();
        let row = db.find_entry_by_id(&id).await.unwrap().unwrap();
        assert!(row.vector.is_none());
        assert!(row.topics.is_empty());
        assert!(row.entities.is_empty());

        source.annotations.push(annotation("note", "yellow"));
        source.meta.is_unread = true;
        reconcile_entry(&source, &db, &unread, &bookmarked, &annotations)
            .await
            .unwrap();
        assert!(unread_changes.try_recv().unwrap()[0].is_unread);
        let mut row = db.find_entry_by_id(&id).await.unwrap().unwrap();
        assert_eq!(row.checksum, checksum(&source.meta.title, &source.content));
        assert!(row.vector.is_none());
        assert_eq!(row.entities, ["note"]);
        row.topics = vec!["parent-topic".into()];
        row.vector = Some(vec![0.25; 384]);
        db.upsert(row).await.unwrap();
        // The article file does not record its Feeds, so every rewrite keeps them.
        db.update_feed_members("feed", std::slice::from_ref(&id))
            .await
            .unwrap();

        source.meta.is_favorite = true;
        reconcile_entry(&source, &db, &unread, &bookmarked, &annotations)
            .await
            .unwrap();
        let row = db.find_entry_by_id(&id).await.unwrap().unwrap();
        assert!(row.is_favorite);
        assert_eq!(row.vector, Some(vec![0.25; 384]));
        assert_eq!(row.topics, ["parent-topic"]);
        assert_eq!(row.entities, ["note"]);
        assert_eq!(row.feeds, ["feed"]);

        source.content.push_str(" edited");
        reconcile_entry(&source, &db, &unread, &bookmarked, &annotations)
            .await
            .unwrap();
        let edited = db.find_entry_by_id(&id).await.unwrap().unwrap();
        assert_ne!(edited.checksum, row.checksum);
        assert!(edited.vector.is_none());
        assert_eq!(edited.topics, row.topics);
        assert_eq!(edited.entities, row.entities);
        assert_eq!(edited.feeds, row.feeds);

        update_entry_vector_with(&source, &db, true, |_, _| {
            std::future::ready(Ok(vec![0.5; 384]))
        })
        .await
        .unwrap();
        let embedded = db.find_entry_by_id(&id).await.unwrap().unwrap();
        assert_eq!(embedded.vector, Some(vec![0.5; 384]));
        assert_eq!(embedded.feeds, ["feed"]);
    }

    #[tokio::test]
    async fn topic_upsert_retains_indexed_fields_and_invalidates_stale_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut topic = Topic {
            id: "topic".into(),
            title: "Topic".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: None,
            summary: None,
            threshold: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
        };

        upsert_topic_row(&topic, &db).await.unwrap();
        let row = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert!(row.vector.is_none());
        assert!(row.topics.is_empty());
        assert!(row.entities.is_empty());

        topic.is_favorite = true;
        upsert_topic_row(&topic, &db).await.unwrap();
        let mut row = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert!(row.is_favorite);
        assert!(row.vector.is_none());
        row.topics = vec!["parent-topic".into()];
        row.entities = vec!["member".into()];
        row.vector = Some(vec![0.5; 384]);
        db.upsert(row).await.unwrap();

        topic.is_favorite = false;
        upsert_topic_row(&topic, &db).await.unwrap();
        let row = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert!(!row.is_favorite);
        assert_eq!(row.vector, Some(vec![0.5; 384]));
        assert_eq!(row.topics, ["parent-topic"]);
        assert_eq!(row.entities, ["member"]);

        topic.title.push_str(" edited");
        upsert_topic_row(&topic, &db).await.unwrap();
        let edited = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert_ne!(edited.checksum, row.checksum);
        assert!(edited.vector.is_none());
        assert_eq!(edited.topics, row.topics);
        assert_eq!(edited.entities, row.entities);

        let mut superseded = topic.clone();
        superseded.title = "Topic".into();
        let unexpected = |_: String, _: String| async { panic!("the row must not be embedded") };
        assert!(
            !update_topic_vector_with(&superseded, &db, unexpected)
                .await
                .unwrap()
        );
        let pending = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert_eq!(pending.title, topic.title);
        assert!(pending.vector.is_none());

        assert!(
            update_topic_vector_with(&topic, &db, |_, _| {
                std::future::ready(Ok(vec![0.25; 384]))
            })
            .await
            .unwrap()
        );
        let embedded = db.find_entry_by_id(&topic.id).await.unwrap().unwrap();
        assert_eq!(embedded.vector, Some(vec![0.25; 384]));
        assert_eq!(embedded.entities, ["member"]);
        assert!(
            update_topic_vector_with(&topic, &db, unexpected)
                .await
                .unwrap()
        );

        db.delete_by_id(&topic.id).await.unwrap();
        assert!(
            !update_topic_vector_with(&topic, &db, unexpected)
                .await
                .unwrap()
        );
        assert!(db.find_entry_by_id(&topic.id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn tag_assignment_delta_preserves_vectors_state_and_rebuilds_from_source_labels() {
        let dir = tempfile::tempdir().unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let registry = writer
            .discover_tags(vec!["Research".into(), "Work".into()])
            .await
            .unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let mut source = article(vec![]);
        source.meta.tags = crate::domain::TagValues::Known(vec!["Research".into()]);
        source.meta.tag_ids = crate::domain::TagValues::Known(
            registry.resolver().resolve(&["Research".into()]).unwrap(),
        );
        source.meta.is_unread = true;
        source.meta.color = Some("blue".into());
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&source, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        let mut row = db.find_entry_by_id(&source.meta.id).await.unwrap().unwrap();
        row.vector = Some(vec![0.5; 384]);
        db.upsert(row).await.unwrap();
        let row = db.find_entry_by_id(&source.meta.id).await.unwrap().unwrap();
        let change = crate::tags::EntryTagChange {
            entry_id: source.meta.id.clone(),
            tag_id: registry.tags[1].id.clone(),
            assigned: true,
        };
        update_entry_tag(&db, &change).await.unwrap();
        update_entry_tag(&db, &change).await.unwrap();
        let after = db.find_entry_by_id(&source.meta.id).await.unwrap().unwrap();
        assert_eq!(
            after.tags,
            registry
                .tags
                .iter()
                .map(|t| t.id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(after.vector, row.vector);
        assert_eq!(after.checksum, row.checksum);
        assert_eq!(after.is_unread, row.is_unread);
        assert_eq!(after.color, row.color);
        let changes = std::collections::HashMap::from([(change.tag_id.clone(), true)]);
        reconcile_entry_with_tag_changes(
            &source,
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
            Some(&changes),
            None,
            None,
        )
        .await
        .unwrap();
        assert!(
            db.find_entry_by_id(&source.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags
                .contains(&change.tag_id)
        );

        update_entry_tag(
            &db,
            &crate::tags::EntryTagChange {
                assigned: false,
                ..change
            },
        )
        .await
        .unwrap();
        assert_eq!(
            db.find_entry_by_id(&source.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags,
            row.tags
        );
        source.meta.tags = crate::domain::TagValues::Known(vec!["Work".into()]);
        source.meta.tag_ids =
            crate::domain::TagValues::Known(registry.resolver().resolve(&["Work".into()]).unwrap());
        reconcile_entry(&source, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        assert_eq!(
            db.find_entry_by_id(&source.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags,
            vec![registry.tags[1].id.clone()]
        );
        source.meta.tag_ids = crate::domain::TagValues::Known(vec![]);
        reconcile_entry(&source, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        assert!(
            db.find_entry_by_id(&source.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_pending_vector_completion_preserves_newer_assignments() {
        let dir = tempfile::tempdir().unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let registry = writer
            .discover_tags(vec!["Old".into(), "New".into()])
            .await
            .unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let mut queued = article(vec![]);
        queued.meta.tags = crate::domain::TagValues::Known(vec!["Old".into()]);
        queued.meta.tag_ids =
            crate::domain::TagValues::Known(registry.resolver().resolve(&["Old".into()]).unwrap());
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&queued, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        let mut latest = db.find_entry_by_id(&queued.meta.id).await.unwrap().unwrap();
        latest.tags = registry.resolver().resolve(&["New".into()]).unwrap();
        db.upsert(latest).await.unwrap();
        update_entry_vector_with(&queued, &db, true, |_, _| {
            std::future::ready(Ok(vec![0.5; 384]))
        })
        .await
        .unwrap();
        let completed = db.find_entry_by_id(&queued.meta.id).await.unwrap().unwrap();
        assert_eq!(
            completed.tags,
            registry.resolver().resolve(&["New".into()]).unwrap()
        );
        assert_eq!(completed.vector, Some(vec![0.5; 384]));
        let mut summary = queued.clone();
        summary.meta.tag_ids = crate::domain::TagValues::Unknown;
        reconcile_entry(&summary, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        assert_eq!(
            db.find_entry_by_id(&queued.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags,
            completed.tags
        );
        summary.meta.tag_ids = crate::domain::TagValues::Known(Vec::new());
        reconcile_entry(&summary, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        assert!(
            db.find_entry_by_id(&queued.meta.id)
                .await
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn pending_vector_completion_preserves_newer_color_state() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let queued = article(vec![]);
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&queued, &db, &events, &flume::unbounded().0, &annotations)
            .await
            .unwrap();
        for color in [Some("blue"), Some("green"), None] {
            update_entry_state(
                &db,
                &queued.meta.id,
                Some(true),
                Some(color.map(str::to_owned)),
                Some(true),
                &events,
                &flume::unbounded().0,
            )
            .await
            .unwrap();
            let mut current = db.find_entry_by_id(&queued.meta.id).await.unwrap().unwrap();
            current.vector = None;
            db.upsert(current).await.unwrap();
            update_entry_vector_with(&queued, &db, true, |_, _| {
                std::future::ready(Ok(vec![0.1; 384]))
            })
            .await
            .unwrap();
            let row = db.find_entry_by_id(&queued.meta.id).await.unwrap().unwrap();
            assert_eq!(row.color, color.unwrap_or(""));
            assert!(row.is_unread && row.is_favorite);
            assert!(row.vector.is_some());
        }
    }

    #[tokio::test]
    async fn queued_annotation_embedding_does_not_recreate_deleted_annotation() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let queued = article(vec![annotation("deleted", "yellow")]);
        let (tx, _) = flume::unbounded();
        let (state_tx, _) = flume::unbounded();
        reconcile_entry(&queued, &db, &state_tx, &flume::unbounded().0, &tx)
            .await
            .unwrap();
        reconcile_annotations(&article(vec![]), &db, &tx)
            .await
            .unwrap();

        update_annotation_vectors(&queued.annotations, &db, |_, _| async {
            panic!("a deleted annotation must not be embedded")
        })
        .await
        .unwrap();

        assert!(db.find_entry_by_id("deleted").await.unwrap().is_none());
        assert!(
            db.find_entry_by_id("article-1")
                .await
                .unwrap()
                .unwrap()
                .entities
                .is_empty()
        );
    }

    #[tokio::test]
    async fn queued_annotation_embedding_does_not_overwrite_newer_content() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let queued = article(vec![annotation("edited", "yellow")]);
        let mut current = queued.clone();
        current.annotations[0].comment = Some("newer comment".into());
        let (tx, _) = flume::unbounded();
        reconcile_annotations(&current, &db, &tx).await.unwrap();

        update_annotation_vectors(&queued.annotations, &db, |_, _| async {
            panic!("a superseded annotation snapshot must not be embedded")
        })
        .await
        .unwrap();

        let row = db.find_entry_by_id("edited").await.unwrap().unwrap();
        assert_eq!(row.checksum, annotation_checksum(&current.annotations[0]));
        assert!(row.vector.is_none());
    }

    #[tokio::test]
    async fn queued_annotation_embedding_preserves_current_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let queued = article(vec![annotation("pending", "yellow")]);
        let mut current = queued.clone();
        current.annotations[0].color = "blue".into();
        db.upsert(annotation_embedding_entry(
            &current.meta,
            &current.annotations[0],
            vec!["topic".into()],
            None,
        ))
        .await
        .unwrap();

        update_annotation_vectors(&queued.annotations, &db, |_, _| async {
            Ok(vec![0.1; 384])
        })
        .await
        .unwrap();

        let row = db.find_entry_by_id("pending").await.unwrap().unwrap();
        assert_eq!(row.vector, Some(vec![0.1; 384]));
        assert_eq!(row.color, "blue");
        assert_eq!(row.topics, vec!["topic"]);
    }

    #[tokio::test]
    async fn entry_reconciliation_corrects_comment_changes_when_membership_is_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut current = article(vec![annotation("edited", "yellow")]);
        let (state_tx, _) = flume::unbounded();
        let (annotation_tx, _) = flume::unbounded();
        reconcile_entry(
            &current,
            &db,
            &state_tx,
            &flume::unbounded().0,
            &annotation_tx,
        )
        .await
        .unwrap();
        current.annotations[0].comment = Some("a comment edited outside the app".into());
        reconcile_entry(
            &current,
            &db,
            &state_tx,
            &flume::unbounded().0,
            &annotation_tx,
        )
        .await
        .unwrap();
        update_annotation_vectors(&current.annotations, &db, |_, body| async move {
            assert_eq!(body, "a comment edited outside the app");
            Ok(vec![0.1; 384])
        })
        .await
        .unwrap();
        let row = db.find_entry_by_id("edited").await.unwrap().unwrap();
        assert_eq!(row.checksum, annotation_checksum(&current.annotations[0]));
        assert_eq!(row.vector, Some(vec![0.1; 384]));
    }

    /// A recolor is delete/create under a new id with unchanged text — the deleted row's
    /// vector moves to the new row (checksum match), so the vector update has
    /// nothing to do.
    #[tokio::test]
    async fn reconcile_annotations_carries_vector_to_rekeyed_row() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();

        let old = annotation("old-id", "yellow");
        let vector = vec![0.5f32; 384];
        db.upsert(annotation_embedding_entry(
            &article(vec![old.clone()]).meta,
            &old,
            vec!["topic-1".to_string()],
            Some(vector.clone()),
        ))
        .await
        .unwrap();

        // The `.md` now holds the same content under a new id with a new color.
        let new = annotation("new-id", "red");
        let (tx, _rx) = flume::unbounded::<ListEntity>();
        reconcile_annotations(&article(vec![new]), &db, &tx)
            .await
            .unwrap();

        assert!(db.find_entry_by_id("old-id").await.unwrap().is_none());
        let row = db.find_entry_by_id("new-id").await.unwrap().unwrap();
        assert_eq!(row.vector, Some(vector), "vector moved, not re-embedded");
        assert_eq!(row.color, "red");
    }

    /// Genuinely new content gets no carried vector — it stays pending for the vector update.
    #[tokio::test]
    async fn reconcile_annotations_leaves_new_content_pending() {
        let dir = tempfile::tempdir().unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();

        let mut new = annotation("new-id", "red");
        new.text = vec!["different text".to_string()];
        new.title = "different text".to_string();
        let (tx, _rx) = flume::unbounded::<ListEntity>();
        reconcile_annotations(&article(vec![new]), &db, &tx)
            .await
            .unwrap();

        let row = db.find_entry_by_id("new-id").await.unwrap().unwrap();
        assert_eq!(row.vector, None);
    }
}
