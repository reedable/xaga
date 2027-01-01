//! The diff stage: walk the filesystem, compare against the index, and stream the corrections. Each entity
//! that differs is streamed to the caller's `CorrectionSink`; the post-walk residue (feed embeds
//! + deletes) is returned. Writable recovery first resumes durable tag conversions, then
//! delegates source reads to persistence and streams ordinary corrections through the sink.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::domain::Knowable;
use crate::embeddings::pipeline::annotation_checksum;
use crate::embeddings::row::{
    article_embed_text, checksum, feed_dates_match, feed_details, feed_embed_text, topic_embed_text,
};
use crate::embeddings::{EmbeddingsDb, EmbeddingsError};
use crate::fs::WalkOutcome;
use crate::library;
use crate::md::md_to_topic;
use crate::persistence::walk::for_each_md_with_writer;
use crate::types::{Article, Feed, Kind};

use super::{CorrectionSink, ScanResidue};

/// Entry files that recovery reads at once. Reading more was no faster when they were not
/// in the file cache. See docs/architecture/runtime/design_scale.md.
const ENTRY_READS: usize = 4;

/// Walks Topics and both Entry locations, comparing each against LanceDB and streaming records
/// that need reconciliation to `sink` (Topics first).
/// Returns the residue that can only be computed after the full walk: feed embeds and deletes.
pub(crate) async fn scan_library<S: CorrectionSink>(
    library_dir: &Path,
    db: &EmbeddingsDb,
    sink: &mut S,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<ScanResidue, EmbeddingsError> {
    scan_library_with(library_dir, db, sink, writer, false).await
}

pub(super) async fn scan_library_at_startup<S: CorrectionSink>(
    library_dir: &Path,
    db: &EmbeddingsDb,
    sink: &mut S,
    writer: &crate::library_writer::LibraryWriter,
) -> Result<ScanResidue, EmbeddingsError> {
    scan_library_with(library_dir, db, sink, Some(writer), true).await
}

async fn scan_library_with<S: CorrectionSink>(
    library_dir: &Path,
    db: &EmbeddingsDb,
    sink: &mut S,
    writer: Option<&crate::library_writer::LibraryWriter>,
    clean_favicons: bool,
) -> Result<ScanResidue, EmbeddingsError> {
    let staged = sink.staged().is_some();
    // Finishing a Tag change writes index rows and finds its files through them, so the service
    // does it after a staged scan has filled the index.
    if let Some(writer) = writer.filter(|_| !staged) {
        crate::tags::conversion::resume(writer, db)
            .await
            .map_err(std::io::Error::other)?;
    }
    let favorites = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?;
    let favorite_targets: HashSet<_> = favorites.targets().into_iter().collect();
    let trashed_ids = db.trashed_ids().await?;
    let commented_ids = db.commented_ids().await?;
    let favorite_ids = db.favorite_ids(Kind::Entry).await?;
    let favorite_topics = db.favorite_ids(Kind::Topic).await?;
    let favorite_feeds = db.favorite_ids(Kind::Feed).await?;
    let db_meta = db.list_entries_meta().await?;
    let import_dates = db.import_dates(None).await?;

    // Embedding is needed when the row is absent, its content changed, or its vector is missing.
    // A staged build finds missing vectors in the index after the scan.
    let needs_embedding = |id: &str, cksum: &str| -> bool {
        match db_meta.get(id) {
            None => true,
            Some((stored, _, has_vector, _, _, _, _, _)) => {
                stored != cksum || (!staged && !has_vector)
            }
        }
    };

    // The annotation rows need reconciling when the entry's recorded annotation membership
    // differs from the `.md`'s annotation set, OR when any annotation row's content diverged:
    // row absent, stored checksum ≠ the `.md`'s (a crash-stranded comment edit), or vector still
    // pending (crash between the row write and the vector update). All diffed against `db_meta` (already loaded)
    // — no per-entry query. Recovery reconciles the checksum of every row it knows about;
    // there is no reason not to (the universal-backstop contract, crash_consistency.md).
    let annotations_differ = |article: &Article| -> bool {
        let membership_differs =
            db_meta
                .get(&article.meta.id)
                .is_some_and(|(_, _, _, _, recorded, _, _, _)| {
                    let recorded: HashSet<&str> = recorded.iter().map(|s| s.as_str()).collect();
                    let current: HashSet<&str> =
                        article.annotations.iter().map(|a| a.id.as_str()).collect();
                    recorded != current
                });
        membership_differs
            || article
                .annotations
                .iter()
                .any(|a| match db_meta.get(&a.id) {
                    None => true,
                    Some((stored, _, has_vector, ..)) => {
                        stored != &annotation_checksum(a) || (!staged && !has_vector)
                    }
                })
    };

    // Reconcile as we walk: record every on-disk id (for `to_delete` below) and stream only the
    // entities that need embedding straight to the sink. Nothing is accumulated here — an object that
    // doesn't need work is dropped the moment the walk moves past it, freeing its content.
    let mut fs_ids: HashSet<String> = HashSet::new();

    // Topics first so they index before articles.
    let topics_outcome = for_each_md_with_writer(
        &library::topics_dir(library_dir),
        &md_to_topic,
        |mut topic| {
            topic.is_favorite =
                favorite_targets.contains(&crate::favorites::FavoriteTarget::Topic {
                    id: topic.id.clone(),
                });
            fs_ids.insert(topic.id.clone());
            if let Some(staged) = sink.staged() {
                staged.record_read();
            }
            if needs_embedding(
                &topic.id,
                &checksum(&topic.title_text(), &topic_embed_text(&topic)),
            ) || favorite_topics.contains(&topic.id) != topic.is_favorite
            {
                match sink.staged() {
                    Some(staged) if db_meta.contains_key(&topic.id) => {
                        staged.stale(Kind::Topic, topic.id);
                    }
                    _ => sink.topic(topic),
                }
            }
        },
        writer,
        crate::persistence::identity::Record::Topic,
        "Topic recovery",
    )
    .await;

    if let Some(writer) = writer {
        writer
            .wait_for_indexed_renames()
            .await
            .map_err(std::io::Error::other)?;
    }
    let mut tags = crate::tags::Tags::read(library_dir)
        .await
        .map_err(std::io::Error::other)?;
    let mut resolver = tags.resolver();
    let mut observed_transitions = HashSet::new();
    let needs_feed = |feed: &Feed| {
        needs_embedding(
            &feed.id,
            &checksum(&feed.title_text(), &feed_embed_text(feed)),
        ) || favorite_feeds.contains(&feed.id) != feed.is_favorite
    };
    let mut feeds = None;
    if let Some(staged) = sink.staged() {
        let mut scanned = scan_feeds(library_dir, db, writer, &needs_feed).await?;
        staged.feed_members = scanned.members.take();
        scanned.ids.iter().for_each(|_| staged.record_read());
        for feed in scanned.differing.drain(..) {
            if db_meta.contains_key(&feed.id) {
                staged.stale(Kind::Feed, feed.id);
            } else {
                staged.feed(&feed);
            }
        }
        feeds = Some(scanned);
    }
    let mut entries_outcome = WalkOutcome::Enumerated;
    // The reads check this before they start, while the loop below can clear it.
    let favicon_scan = Cell::new(writer.filter(|_| clean_favicons).and_then(|writer| {
        writer
            .favicon_scan_generation()
            .map(|generation| (writer, generation))
    }));
    let mut favicons = HashSet::new();
    use futures::StreamExt as _;
    let trash = library::trash_dir(library_dir);
    let trash_paths = match library::check_trash_entry_roots(library_dir) {
        Ok(()) => library::scan_entry_documents(&trash).left_stream(),
        Err(error) => futures::stream::iter([Err(error)]).right_stream(),
    };
    // Reads overlap, but the loop handles the files in the order they were listed. A file in
    // Trash is therefore compared with every file outside it.
    let documents = library::scan_entry_documents(library_dir)
        .chain(trash_paths)
        .map(|document| {
            let (trash, favicon_scan) = (&trash, &favicon_scan);
            async move {
                let (path, selected) = document?;
                if !selected && favicon_scan.get().is_none() {
                    return Ok(None);
                }
                let is_trashed = path.starts_with(trash);
                let identity_writer = writer.filter(|_| selected && !is_trashed);
                let article = crate::persistence::walk::read_parsed_entry(
                    &path,
                    identity_writer,
                    "Entry recovery",
                )
                .await;
                Ok::<_, std::io::Error>(Some((path, selected, is_trashed, article)))
            }
        })
        .buffered(ENTRY_READS);
    futures::pin_mut!(documents);
    while let Some(document) = documents.next().await {
        let (path, selected, is_trashed, article) = match document {
            Ok(Some(document)) => document,
            Ok(None) => continue,
            Err(error) => {
                log::warn!("Entry discovery failed during recovery: {error}");
                entries_outcome = WalkOutcome::Unreadable;
                favicon_scan.set(None);
                continue;
            }
        };
        if !selected && favicon_scan.get().is_none() {
            continue;
        }
        // A shadowed companion still owns its resource references, but should
        // not be corrected or used as the indexed Entry.
        if is_trashed && selected && fs_ids.contains(&crate::util::entity_id(&path)) {
            entries_outcome = WalkOutcome::Unreadable;
            favicon_scan.set(None);
            continue;
        }
        let Ok(mut article) = article else {
            if selected {
                entries_outcome = WalkOutcome::Unreadable;
            }
            favicon_scan.set(None);
            continue;
        };
        if favicon_scan.get().is_some()
            && let Some(hash) = article
                .favicon
                .as_deref()
                .and_then(library::parse_favicon_ref)
        {
            favicons.insert(hash.to_ascii_lowercase());
        }
        if !selected {
            continue;
        }
        article.meta.is_trashed = is_trashed;
        let names = article.meta.tags.as_deref().unwrap_or_default();
        let observations = tags.observation_ids(names);
        let mut resolved_tags = resolver.resolve(names).ok();
        if resolved_tags.is_none()
            || observations
                .iter()
                .any(|id| !observed_transitions.contains(id))
        {
            let writer = writer.ok_or_else(|| {
                std::io::Error::other("unknown article labels require a library writer")
            })?;
            let (current_store, current_ids) = writer
                .resolve_entry_tags(article.meta.id.clone())
                .await
                .map_err(std::io::Error::other)?;
            tags = current_store;
            resolved_tags = Some(current_ids);
            resolver = tags.resolver();
            observed_transitions.extend(observations);
        }
        let resolved_tags = resolved_tags.expect("resolved above or through the writer");
        let mut annotation_tag_ids = article
            .annotations
            .iter()
            .map(|a| resolver.resolve(&a.tags).map(|ids| (a.id.clone(), ids)))
            .collect::<Result<crate::tags::AnnotationTagIds, _>>()
            .ok();
        let annotation_observations = article
            .annotations
            .iter()
            .flat_map(|a| tags.observation_ids(&a.tags))
            .collect::<Vec<_>>();
        if annotation_tag_ids.is_none() || !annotation_observations.is_empty() {
            let writer = writer.ok_or_else(|| {
                std::io::Error::other("annotation label discovery requires a library writer")
            })?;
            let (store, ids) = writer
                .resolve_annotation_tags(article.meta.id.clone())
                .await
                .map_err(std::io::Error::other)?;
            tags = store;
            resolver = tags.resolver();
            annotation_tag_ids = Some(ids);
        }
        let annotation_tag_ids = annotation_tag_ids.expect("resolved above");
        let annotation_tags_differ = annotation_tag_ids.iter().any(|(id, tags)| {
            db_meta
                .get(id)
                .is_none_or(|(_, _, _, _, _, _, _, stored)| stored != tags)
        });
        article.meta.is_favorite = !is_trashed
            && favorite_targets.contains(&crate::favorites::FavoriteTarget::Entry {
                id: article.meta.id.clone(),
            });
        if let Some(staged) = sink.staged() {
            staged.record_read();
        }
        fs_ids.insert(article.meta.id.clone());
        fs_ids.extend(article.annotations.iter().map(|a| a.id.clone()));
        let article_checksum = checksum(&article.meta.title_text(), &article_embed_text(&article));
        let trash_differs = std::iter::once(article.meta.id.as_str())
            .chain(
                article
                    .annotations
                    .iter()
                    .map(|annotation| annotation.id.as_str()),
            )
            .any(|id| db_meta.contains_key(id) && trashed_ids.contains(id) != is_trashed);
        if trash_differs && !staged {
            db.update_article_trash(&article.meta.id, is_trashed)
                .await?;
        }
        let needs_row = needs_embedding(&article.meta.id, &article_checksum);
        let state_differs = db_meta.get(&article.meta.id).is_some_and(
            |(_, _, _, _, _, unread, color, stored_tags)| {
                *unread != article.meta.is_unread
                    || color.as_str() != article.meta.color.as_deref().unwrap_or("")
                    || stored_tags != &resolved_tags
                    || article.meta.has_comment
                        != Knowable::Known(commented_ids.contains(&article.meta.id))
            },
        );
        if needs_row
            || (staged && trash_differs)
            || state_differs
            || annotations_differ(&article)
            || annotation_tags_differ
            || import_dates.get(&article.meta.id)
                != article
                    .meta
                    .imported_at
                    .as_ref()
                    .known()
                    .and_then(Option::as_ref)
            || favorite_ids.contains(&article.meta.id) != article.meta.is_favorite
        {
            // One row of the unit is enough: inserting the others could repeat it.
            let has_row = db_meta.contains_key(&article.meta.id)
                || article
                    .annotations
                    .iter()
                    .any(|annotation| db_meta.contains_key(&annotation.id));
            if has_row && let Some(staged) = sink.staged() {
                staged.stale(Kind::Entry, article.meta.id);
                continue;
            }
            article.meta.tag_ids = crate::domain::TagValues::Known(resolved_tags.clone());
            for annotation in &mut article.annotations {
                if let Some(ids) = annotation_tag_ids.get(&annotation.id) {
                    annotation.tag_ids = crate::domain::TagValues::Known(ids.clone());
                }
            }
            if article.content.is_empty() && article.annotations.is_empty() {
                sink.entry(article.meta);
            } else {
                sink.article(article, resolved_tags, annotation_tag_ids);
            }
        }
    }

    // Read last unless the rows needed them, so that fewer Feed changes can follow the read.
    let mut feeds = match feeds {
        Some(feeds) => feeds,
        None => scan_feeds(library_dir, db, writer, &needs_feed).await?,
    };
    if let Some(staged) = sink.staged() {
        feeds.members = staged.feed_members.take();
    }

    if let Some((writer, generation)) = favicon_scan.get() {
        if let Err(error) = writer
            .remove_unreferenced_favicons(generation, favicons, None)
            .await
        {
            log::warn!("recovery: shared favicon cleanup failed: {error}");
        }
    }

    // A delete is only legitimate when the source was actually read: an id absent from `fs_ids` /
    // `feed_ids` means "gone from disk" only if the walk that built those sets was complete. If
    // either entity walk could not be fully observed (permission/IO failure — e.g. macOS TCC denying
    // a bundled app access to the library), withhold *all* deletes rather than prune the mirror on
    // a false "empty." The entity walks proxy whole-library readability: entries/topics/feeds share
    // one library root, so an access denial hits them together. Embeds/upserts for whatever *was*
    // read still proceed, and deletes self-heal on the next recovery once the source is readable.
    let source_reliable = topics_outcome == WalkOutcome::Enumerated
        && entries_outcome == WalkOutcome::Enumerated
        && feeds.outcome == WalkOutcome::Enumerated;

    // Compare each cached identity with source identities, including annotations.
    // A surviving parent file does not authorize an annotation absent from it.
    let to_delete: Vec<String> = if source_reliable {
        db_meta
            .into_iter()
            .filter(|(id, (_, _, _, kind, _, _, _, _))| {
                if kind == Kind::Feed.as_str() {
                    !feeds.ids.contains(id)
                } else {
                    !fs_ids.contains(id)
                }
            })
            .map(|(id, _)| id)
            .collect()
    } else {
        log::warn!(
            "recovery: library walk incomplete (topics={topics_outcome:?}, entries={entries_outcome:?}); \
             withholding all deletes to protect the {}-row embeddings mirror",
            db_meta.len()
        );
        Vec::new()
    };

    Ok(ScanResidue {
        to_embed_feeds: feeds.differing,
        feed_members: feeds.members,
        to_delete,
        complete: source_reliable,
    })
}

struct ScannedFeeds {
    ids: HashSet<String>,
    outcome: WalkOutcome,
    /// Each article's Feeds, sorted. `None` when a Feed file could not be read.
    members: Option<HashMap<String, Vec<String>>>,
    /// The Feeds whose rows are missing or differ from their files.
    differing: Vec<Feed>,
}

/// Reads every Feed file and compares it with its row. `needs_row` compares what the metadata read
/// at the start of recovery covers.
async fn scan_feeds(
    library_dir: &Path,
    db: &EmbeddingsDb,
    writer: Option<&crate::library_writer::LibraryWriter>,
    needs_row: &impl Fn(&Feed) -> bool,
) -> Result<ScannedFeeds, EmbeddingsError> {
    // Feed dates and details are independent of vector inputs. Reconcile a missing publisher
    // date during recovery as well, since the source cannot restore a prior index time.
    let feed_rows = db.feed_rows().await?;
    let (mut feeds, outcome) = match crate::persistence::feeds::discover_feeds(
        library_dir,
        None,
        None,
        true,
        writer,
        "Feed recovery",
    )
    .await
    {
        Ok(result) => result,
        Err(error) => {
            log::warn!("recovery Feed discovery failed: {}", error.code());
            (Vec::new(), WalkOutcome::Unreadable)
        }
    };

    // Each article's Feeds, from every `.atom`. Only a complete walk can say that an
    // article is in no Feed.
    let mut members: HashMap<String, Vec<String>> = HashMap::new();
    for feed in &mut feeds {
        for article in std::mem::take(&mut feed.member_ids)
            .known()
            .unwrap_or_default()
        {
            let feeds = members.entry(article).or_default();
            if !feeds.contains(&feed.id) {
                feeds.push(feed.id.clone());
            }
        }
    }
    members.values_mut().for_each(|feeds| feeds.sort());
    Ok(ScannedFeeds {
        ids: feeds.iter().map(|feed| feed.id.clone()).collect(),
        outcome,
        members: (outcome == WalkOutcome::Enumerated).then_some(members),
        differing: feeds
            .into_iter()
            .filter(|feed| {
                needs_row(feed)
                    || feed_rows.get(&feed.id).is_none_or(|row| {
                        !feed_dates_match(feed, &row.created_at, &row.updated_at)
                            || row.feed_details != feed_details(feed)
                    })
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::EmbeddingEntry;
    use crate::library::LibraryLocation;
    use crate::persistence::articles::{add_annotation, read_article, save_article};
    use crate::types::{Annotation, Topic};

    struct CollectingSink {
        articles: Vec<String>,
    }
    impl CorrectionSink for CollectingSink {
        fn topic(&mut self, _topic: Topic) {}
        fn entry(&mut self, entry: crate::types::Entry) {
            self.articles.push(entry.id);
        }
        fn article(
            &mut self,
            article: Article,
            _tag_ids: Vec<String>,
            _annotation_tag_ids: crate::tags::AnnotationTagIds,
        ) {
            self.articles.push(article.meta.id.clone());
        }
    }

    fn annotation_row(annotation: &Annotation, checksum: &str) -> EmbeddingEntry {
        EmbeddingEntry {
            id: annotation.id.clone(),
            kind: Kind::Annotation,
            source: String::new(),
            title: annotation.title.clone(),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            published_at: String::new(),
            updated_at: String::new(),
            checksum: checksum.to_string(),
            reference: annotation.reference.clone(),
            color: annotation.color.clone(),
            summary: String::new(),
            tags: vec![],
            topics: vec![],
            entities: vec![],
            feeds: vec![],
            feed_details: None,
            imported_at: String::new(),
            has_comment: false,
            is_unread: false,
            is_favorite: false,
            is_trashed: false,
            vector: Some(vec![0.5f32; 384]),
        }
    }

    #[tokio::test]
    async fn startup_favicon_cleanup_preserves_shared_and_shadowed_references() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let icon = |name| library::favicon_path(library, name);
        fs::create_dir_all(library::favicons_dir(library)).unwrap();
        for name in ["shared", "companion", "orphan"] {
            fs::write(icon(name), name).unwrap();
        }

        let shadowed = library::pdf_entry_path(library, "first");
        let document = |id, favicon: Option<&str>| {
            let field = favicon
                .map(|name| format!("favicon: {}\n", library::favicon_ref(name)))
                .unwrap_or_default();
            format!("---\nid: {id}\nsource: https://example.org/{id}\ntitle: Saved\n{field}---\n")
        };
        for (path, id, name) in [
            (library::entry_path(library, "first"), "first", "shared"),
            (library::entry_path(library, "second"), "second", "shared"),
            (shadowed.clone(), "first", "COMPANION"),
            (library::entry_path(library, "edited"), "edited", "orphan"),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, document(id, Some(name))).unwrap();
        }
        fs::write(
            library::entry_path(library, "edited"),
            document("edited", None),
        )
        .unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        scan_library(library, &db, &mut sink, None).await.unwrap();
        assert!(icon("orphan").is_file());

        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(library),
            library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        // A skipped companion still makes the reference scan incomplete if it cannot be read.
        fs::write(&shadowed, [0xff]).unwrap();
        scan_library_at_startup(library, &db, &mut sink, &writer)
            .await
            .unwrap();
        assert!(icon("orphan").is_file());
        assert!(icon("companion").is_file());

        fs::write(&shadowed, document("first", Some("COMPANION"))).unwrap();
        sink.articles.clear();
        scan_library_at_startup(library, &db, &mut sink, &writer)
            .await
            .unwrap();
        assert!(!icon("orphan").exists());
        assert_eq!(fs::read_to_string(icon("shared")).unwrap(), "shared");
        assert_eq!(fs::read_to_string(icon("companion")).unwrap(), "companion");
        sink.articles.sort();
        assert_eq!(sink.articles, ["edited", "first", "second"]);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn recovery_records_which_articles_have_a_comment() {
        struct Entries(Vec<crate::types::Entry>);
        impl CorrectionSink for Entries {
            fn topic(&mut self, _: crate::types::Topic) {}
            fn entry(&mut self, entry: crate::types::Entry) {
                self.0.push(entry);
            }
            fn article(
                &mut self,
                article: Article,
                _: Vec<String>,
                _: crate::tags::AnnotationTagIds,
            ) {
                self.0.push(article.meta);
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let document = |id: &str, comment: &str| {
            let path = library::entry_path(library, id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let raw = format!(
                "---\nsource: https://example.org/{id}\ntitle: {id}\ncreated: 2026-01-01T00:00:00Z\nsummary: S\n{comment}---\n"
            );
            std::fs::write(path, raw).unwrap();
        };
        document("commented", "comment: Mine\n");
        document("plain", "");
        let (events, _changes) = flume::unbounded();
        let unread = flume::unbounded().0;
        let annotation = flume::unbounded().0;
        let scan = async |db: &EmbeddingsDb| {
            let mut found = Entries(vec![]);
            scan_library(library, db, &mut found, None).await.unwrap();
            for entry in &found.0 {
                let mut row = db.find_entry_by_id(&entry.id).await.unwrap();
                if row.is_none() {
                    crate::embeddings::pipeline::reconcile_snapshot(
                        entry.into(),
                        db,
                        &unread,
                        &events,
                        &annotation,
                        None,
                        None,
                        None,
                    )
                    .await
                    .unwrap();
                    row = db.find_entry_by_id(&entry.id).await.unwrap();
                } else {
                    crate::embeddings::pipeline::reconcile_entries(
                        &[entry.into()],
                        db,
                        &unread,
                        &events,
                        &annotation,
                    )
                    .await
                    .unwrap();
                }
                // A complete row has a vector, so only its state can differ.
                let mut row = db
                    .find_entry_by_id(&row.unwrap().id)
                    .await
                    .unwrap()
                    .unwrap();
                row.vector = Some(vec![0.5; 384]);
                db.upsert(row).await.unwrap();
            }
            let mut ids: Vec<_> = found.0.into_iter().map(|entry| entry.id).collect();
            ids.sort();
            ids
        };
        let commented = |id: &str| HashSet::from([id.to_owned()]);

        // A rebuilt index has the record.
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(scan(&db).await, ["commented", "plain"]);
        assert_eq!(db.saved_ids().await.unwrap(), commented("commented"));

        // An index from before the record gains it, by correcting only the commented article.
        db.drop_column("has_comment").await;
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(scan(&db).await, ["commented"]);
        assert_eq!(db.commented_ids().await.unwrap(), commented("commented"));
        assert!(scan(&db).await.is_empty());

        // Comments changed outside Xaga.
        document("commented", "");
        document("plain", "comment: Added\n");
        assert_eq!(scan(&db).await, ["commented", "plain"]);
        assert_eq!(db.saved_ids().await.unwrap(), commented("plain"));
        assert!(scan(&db).await.is_empty());
    }

    #[tokio::test]
    async fn recovery_reconciles_feed_dates_independently_of_the_vector() {
        let dir = tempfile::tempdir().unwrap();
        let path = library::feed_path(dir.path(), "feed");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
                <id>publisher</id><title>Feed</title><updated>2026-02-01T00:00:00Z</updated>
                <xaga:id>feed</xaga:id><xaga:created_at>2026-01-01T00:00:00Z</xaga:created_at>
                <xaga:publisher_updated>true</xaga:publisher_updated>
                </feed>"#,
        )
        .unwrap();
        let (feeds, _) = crate::persistence::feeds::discover_feeds(
            dir.path(),
            None,
            None,
            false,
            None,
            "Feed recovery",
        )
        .await
        .unwrap();
        let feed = &feeds[0];

        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut row = EmbeddingEntry::from_feed(feed, Some(vec![0.5; 384]));
        row.created_at.clear();
        row.updated_at.clear();
        db.upsert(row).await.unwrap();

        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        assert_eq!(residue.to_embed_feeds.len(), 1);
        let row = EmbeddingEntry::from_feed(&residue.to_embed_feeds[0], Some(vec![0.5; 384]));
        assert_eq!(row.created_at, feed.created_at);
        assert_eq!(Some(row.updated_at.as_str()), feed.updated_at.as_deref());
        db.upsert(row).await.unwrap();
        let residue = scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        assert!(residue.to_embed_feeds.is_empty());

        // An upgraded library's table has no details, and an edit made outside Xaga leaves
        // outdated ones. Recovery finds both, and the correction keeps the vector.
        db.drop_column("feed_details").await;
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        for edited in [false, true] {
            if edited {
                let entry = r#"<entry><id>e</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link href="https://example.test/e"/></entry></feed>"#;
                let xml = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, xml.replace("</feed>", entry)).unwrap();
            }
            let residue = scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            let [outdated] = &residue.to_embed_feeds[..] else {
                panic!("the Feed's details must be corrected")
            };
            assert_eq!(outdated.entry_count, usize::from(edited));
            crate::embeddings::pipeline::upsert_feed_row(outdated, &db)
                .await
                .unwrap();
            let row = db.find_entry_by_id("feed").await.unwrap().unwrap();
            assert_eq!(row.feed_details, feed_details(outdated));
            assert!(row.vector.is_some());
            let residue = scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert!(residue.to_embed_feeds.is_empty());
        }

        let mut undated = feed.clone();
        undated.updated_at = None;
        let before = chrono::Utc::now();
        let row = EmbeddingEntry::from_feed(&undated, None);
        let indexed_at = chrono::DateTime::parse_from_rfc3339(&row.updated_at).unwrap();
        assert!(indexed_at >= before && indexed_at <= chrono::Utc::now());
    }

    #[tokio::test]
    async fn recovery_lists_each_article_with_the_feeds_that_list_it() {
        let dir = tempfile::tempdir().unwrap();
        let entry = |url: &str| {
            format!(
                r#"<entry><id>{url}</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="{url}"/></entry>"#
            )
        };
        let feed = |id: &str, entries: &[&str]| {
            let path = library::feed_path(dir.path(), id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let entries: String = entries.iter().map(|url| entry(url)).collect();
            std::fs::write(
                path,
                format!(
                    r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{id}</id><title>{id}</title><updated>2026-01-01T00:00:00Z</updated>{entries}</feed>"#
                ),
            )
            .unwrap();
        };
        feed("news", &["https://a.example/1", "https://a.example/2"]);
        feed("digest", &["https://a.example/2"]);
        let id = |url: &str| {
            let xml = format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>x</id><title>x</title><updated>2026-01-01T00:00:00Z</updated>{}</feed>"#,
                entry(url)
            );
            crate::atom::entry_ids(&crate::atom::parse_atom(&xml).unwrap()).remove(0)
        };

        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        let members = residue.feed_members.unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[&id("https://a.example/1")], ["news"]);
        assert_eq!(members[&id("https://a.example/2")], ["digest", "news"]);
        assert!(
            residue
                .to_embed_feeds
                .iter()
                .all(|feed| feed.member_ids == Knowable::Unknown)
        );
    }

    #[tokio::test]
    async fn skipped_parse_failures_warn_once_and_preserve_valid_records() {
        crate::test_log::record();

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let entry = library::entry_path(library, "broken-entry");
        let topic = library::topic_path(library, "broken-topic");
        let feed = library::feed_path(library, "broken-feed");
        // Padding gives these records error positions no other test produces.
        let malformed_md = &format!(
            "---\ntitle: \"{}private-markdown-excerpt\\q\"\n---\nprivate-body",
            "x".repeat(4321)
        );
        let malformed_atom = &format!("<feed>{}<private-xml-element></feed>", " ".repeat(4321));
        for (path, raw) in [
            (&entry, malformed_md),
            (&topic, malformed_md),
            (&feed, malformed_atom),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, raw).unwrap();
        }

        let valid_md = "---\nid: valid\nsource: https://example.org/a\ntitle: Saved\n---\nBody";
        std::fs::write(library::entry_path(library, "valid"), valid_md).unwrap();
        std::fs::write(library::topic_path(library, "valid"), valid_md).unwrap();
        std::fs::write(
            library::feed_path(library, "valid"),
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>publisher</id><title>Saved</title><updated>2026-01-01T00:00:00Z</updated></feed>"#,
        )
        .unwrap();

        let mut entries = Vec::new();
        let entries_outcome = crate::persistence::walk::for_each_entry(
            library,
            |(entry, _)| entries.push(entry.id),
            None,
        )
        .await;
        assert_eq!(entries_outcome, WalkOutcome::Unreadable);
        assert_eq!(entries, ["valid"]);
        let topics = crate::persistence::topics::list_topics_with_writer(library, None)
            .await
            .unwrap();
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].id, "valid");
        let feeds = crate::persistence::feeds::list_feeds_with_writer(
            library,
            &crate::persistence::feeds::FeedStateIds::default(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(feeds.len(), 1);
        assert_eq!(feeds[0].id, "valid");

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert_eq!(sink.articles, ["valid"]);
        assert_eq!(residue.to_embed_feeds.len(), 1);
        assert_eq!(residue.to_embed_feeds[0].id, "valid");

        let warnings = crate::test_log::warnings("xaga_core::persistence::walk");
        for (path, entity, category, location, raw) in [
            (
                &entry,
                "Entry",
                "YAML frontmatter (Syntax)",
                "frontmatter line",
                malformed_md,
            ),
            (
                &topic,
                "Topic",
                "YAML frontmatter (Syntax)",
                "frontmatter line",
                malformed_md,
            ),
            (
                &feed,
                "Feed",
                "invalid Atom XML",
                "normalized byte",
                malformed_atom,
            ),
        ] {
            let folder = path
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap();
            for operation in ["discovery", "recovery"] {
                let matching: Vec<_> = warnings
                    .iter()
                    .filter(|line| line.contains(&format!("{entity} {operation}")))
                    .filter(|line| line.contains(" 43"))
                    .collect();
                assert_eq!(matching.len(), 1, "{warnings:?}");
                let warning = matching[0];
                assert!(warning.contains(&format!("in {folder}:")), "{warning}");
                assert!(warning.contains(category), "{warning}");
                assert!(warning.contains(location), "{warning}");
                assert!(!warning.contains("private-"), "{warning}");
                assert!(!warning.contains("broken-"), "{warning}");
            }
            assert_eq!(&std::fs::read_to_string(path).unwrap(), raw);
        }
    }

    #[tokio::test]
    async fn identity_rejection_in_each_source_withholds_all_absence_deletions() {
        for kind in [Kind::Entry, Kind::Topic, Kind::Feed] {
            let dir = tempfile::tempdir().unwrap();
            let path = match kind {
                Kind::Entry => library::entry_path(dir.path(), "indexed"),
                Kind::Topic => library::topic_path(dir.path(), "indexed"),
                _ => library::feed_path(dir.path(), "indexed"),
            };
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let raw = if kind == Kind::Feed {
                format!(
                    r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:x="{}"><id>publisher</id><title>Feed</title><updated>2026-01-01T00:00:00Z</updated><x:id>conflicting</x:id></feed>"#,
                    crate::atom::XAGA_NAMESPACE
                )
            } else {
                "---\nid: conflicting\ntitle: Saved\n---\n\nBody\n".into()
            };
            std::fs::write(&path, &raw).unwrap();
            let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
                .await
                .unwrap();
            let row = EmbeddingEntry::from_article(
                &Article {
                    comment: None,
                    meta: crate::types::Entry {
                        resource_reference: Default::default(),
                        imported_at: Default::default(),
                        tag_ids: Default::default(),
                        is_trashed: false,
                        has_comment: Default::default(),
                        has_annotations: Default::default(),
                        id: "absent".into(),
                        url: "https://example.org/a".into(),
                        title: "Cached".into(),
                        created_at: "2026-01-01".into(),
                        published_at: None,
                        updated_at: None,
                        summary: None,
                        is_unread: false,
                        is_favorite: false,
                        color: None,
                        tags: crate::domain::TagValues::Unknown,
                    },
                    content: "Body".into(),
                    annotations: vec![],
                    favicon: None,
                },
                Some(vec![0.5; 384]),
                vec![],
            );
            db.upsert(row).await.unwrap();
            let mut sink = CollectingSink { articles: vec![] };
            let residue = scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert!(residue.to_delete.is_empty());
            assert!(residue.to_embed_feeds.is_empty());
            assert!(sink.articles.is_empty());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
            std::fs::remove_file(&path).unwrap();
            let residue = scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert_eq!(residue.to_delete, vec!["absent"]);
        }
    }

    fn write_entry(path: &Path, fields: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!("---\nsource: https://example.org/a\ntitle: Saved\n{fields}---\n\nBody\n"),
        )
        .unwrap();
    }

    #[tokio::test]
    async fn overlapping_reads_keep_file_order_and_save_ids_and_tags_once() {
        use futures::TryStreamExt as _;

        const FILES: usize = ENTRY_READS * 3;
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let trash = library::trash_dir(library);
        for index in 0..FILES {
            // Files of different sizes finish their reads out of order.
            let summary = "Long. ".repeat((FILES - index) * 2_000);
            write_entry(
                &library::entry_path(library, &format!("entry-{index}")),
                &format!("summary: {summary}\ntags: [Shared, Tag {index}]\n"),
            );
        }
        write_entry(&library::entry_path(&trash, "entry-0"), "id: entry-0\n");
        write_entry(&library::entry_path(&trash, "trashed"), "id: trashed\n");
        let mut listed: Vec<_> = library::scan_entry_documents(library)
            .map_ok(|(path, _)| crate::util::entity_id(&path))
            .try_collect()
            .await
            .unwrap();
        assert_eq!(listed.len(), FILES);
        listed.push("trashed".into());

        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(library),
            library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library_at_startup(library, &db, &mut sink, &writer)
            .await
            .unwrap();
        assert_eq!(sink.articles, listed);
        assert!(!residue.complete, "entry-0 is also in Trash");

        for index in 0..FILES {
            let id = format!("entry-{index}");
            let raw = std::fs::read_to_string(library::entry_path(library, &id)).unwrap();
            assert_eq!(raw.matches(&format!("id: \"{id}\"\n")).count(), 1, "{id}");
        }
        let tags = crate::tags::Tags::read(library).await.unwrap();
        let names: Vec<_> = (0..FILES).map(|index| format!("Tag {index}")).collect();
        let mut ids = tags.resolver().resolve(&names).unwrap();
        ids.extend(tags.resolver().resolve(&["Shared".into()]).unwrap());
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), FILES + 1);
        let saved = std::fs::read_to_string(library::tags_path(library)).unwrap();
        assert_eq!(saved.matches("Shared").count(), 1, "{saved}");
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn one_rejected_file_among_overlapping_reads_is_skipped_and_logged_once() {
        crate::test_log::record();

        const FILES: usize = ENTRY_READS * 2 + 1;
        let too_large = " ".repeat(crate::fs::MAX_MD_BYTES as usize + 1);
        // Padding gives the malformed file an error position no other test produces.
        let malformed = format!("---\ntitle: \"{}private\\q\"\n---\nBody", "x".repeat(6543));
        for (name, rejected, warnings) in [
            (
                "conflicting ID",
                "---\nid: other\ntitle: Saved\n---\nBody",
                0,
            ),
            ("over the size limit", &too_large, 0),
            ("malformed", &malformed, 1),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let library = dir.path();
            let path = |index| library::entry_path(library, &format!("entry-{index}"));
            for index in 0..FILES {
                write_entry(&path(index), "");
            }
            std::fs::write(path(ENTRY_READS), rejected).unwrap();
            let writer = crate::library_writer::LibraryWriter::start(
                LibraryLocation::local(library),
                library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
            );
            let db = EmbeddingsDb::open(&LibraryLocation::local(library))
                .await
                .unwrap();
            let mut sink = CollectingSink { articles: vec![] };
            let residue = scan_library_at_startup(library, &db, &mut sink, &writer)
                .await
                .unwrap();
            assert!(!residue.complete, "{name}");
            sink.articles.sort();
            let expected: Vec<_> = (0..FILES)
                .filter(|index| *index != ENTRY_READS)
                .map(|index| format!("entry-{index}"))
                .collect();
            assert_eq!(sink.articles, expected, "{name}");
            assert_eq!(
                std::fs::read_to_string(path(ENTRY_READS)).unwrap(),
                rejected,
                "{name}"
            );
            for id in expected {
                let raw = std::fs::read_to_string(library::entry_path(library, &id)).unwrap();
                assert!(raw.contains(&format!("id: \"{id}\"\n")), "{name}: {raw}");
            }
            let logged: Vec<_> = crate::test_log::warnings("xaga_core::persistence::walk")
                .into_iter()
                .filter(|line| line.contains("Entry recovery") && line.contains(" 65"))
                .collect();
            assert_eq!(logged.len(), warnings, "{name}: {logged:?}");
            assert!(!logged.iter().any(|line| line.contains("private")));
            assert!(!logged.iter().any(|line| line.contains("entry-")));
            writer.shutdown().await;
        }
    }

    #[tokio::test]
    async fn one_unreadable_file_among_overlapping_reads_withholds_deletes_and_favicon_cleanup() {
        const FILES: usize = ENTRY_READS * 2 + 1;
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let path = |index| library::entry_path(library, &format!("entry-{index}"));
        for index in 0..FILES {
            write_entry(&path(index), &format!("id: entry-{index}\n"));
        }
        let favicon = library::favicon_path(library, "orphan");
        std::fs::create_dir_all(library::favicons_dir(library)).unwrap();
        std::fs::write(&favicon, "orphan").unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut absent = read_article(library, "entry-0").await.unwrap();
        absent.meta.id = "absent".into();
        db.upsert(EmbeddingEntry::from_article(&absent, None, vec![]))
            .await
            .unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(library),
            library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        let saved = std::fs::read(path(ENTRY_READS)).unwrap();
        std::fs::write(path(ENTRY_READS), [0xff]).unwrap();

        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library_at_startup(library, &db, &mut sink, &writer)
            .await
            .unwrap();
        assert_eq!(sink.articles.len(), FILES - 1);
        assert!(!residue.complete);
        assert!(residue.to_delete.is_empty());
        assert!(favicon.is_file());

        std::fs::write(path(ENTRY_READS), saved).unwrap();
        let residue = scan_library_at_startup(library, &db, &mut sink, &writer)
            .await
            .unwrap();
        assert!(residue.complete);
        assert_eq!(residue.to_delete, ["absent"]);
        assert!(!favicon.exists());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn recovery_deletes_orphan_annotation_without_deleting_its_parent_or_live_annotation() {
        let dir = tempfile::tempdir().unwrap();
        let path = library::entry_path(dir.path(), "entry");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: Saved\n---\n\nBody\n",
        )
        .unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let live = Annotation {
            tag_ids: Default::default(),
            tags: vec![],
            id: "live".into(),
            title: "Passage".into(),
            reference: "entry".into(),
            text: vec!["Passage".into()],
            occurrence: vec![0],
            color: "blue".into(),
            comment: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        add_annotation(
            dir.path(),
            "entry",
            live.clone(),
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(dir.path(), "entry").await.unwrap();
        db.upsert(EmbeddingEntry::from_article(
            &article,
            Some(vec![0.1; 384]),
            Vec::new(),
        ))
        .await
        .unwrap();
        db.upsert(annotation_row(&live, &annotation_checksum(&live)))
            .await
            .unwrap();
        let mut deleted = live.clone();
        deleted.id = "deleted".into();
        db.upsert(annotation_row(&deleted, &annotation_checksum(&deleted)))
            .await
            .unwrap();

        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        assert_eq!(residue.to_delete, vec!["deleted"]);
    }

    #[tokio::test]
    async fn recovery_restores_import_dates_from_the_saved_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = library::entry_path(dir.path(), "entry");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let date = "2026-12-26T10:00:00+00:00";
        let document = |imported: &str| {
            format!("---\nsource: https://example.org/a\ntitle: Saved\n{imported}---\n\nBody\n")
        };
        std::fs::write(&path, document(&format!("imported: {date}\n"))).unwrap();
        let article = read_article(dir.path(), "entry").await.unwrap();
        assert_eq!(
            article.meta.imported_at,
            Knowable::Known(Some(date.to_owned()))
        );
        let row = || EmbeddingEntry::from_article(&article, Some(vec![0.1; 384]), Vec::new());

        // An index from before the column has no dates, and reads as having none.
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        db.upsert(row()).await.unwrap();
        db.drop_column("imported_at").await;
        assert!(db.import_dates(None).await.unwrap().is_empty());
        let listed = db.list_imported_entries(crate::types::EntityFilter::All);
        assert!(listed.await.unwrap().is_empty());

        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        // A date missing from the index is restored, and one the file lost is removed.
        for (imported, expected) in [
            (format!("imported: {date}\n"), Some(date)),
            (String::new(), None),
        ] {
            std::fs::write(&path, document(&imported)).unwrap();
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert_eq!(sink.articles, ["entry"]);
            let article = read_article(dir.path(), "entry").await.unwrap();
            let (unread, _) = flume::unbounded();
            let (bookmarked, _) = flume::unbounded();
            let (annotations, _) = flume::unbounded();
            crate::embeddings::pipeline::reconcile_entry(
                &article,
                &db,
                &unread,
                &bookmarked,
                &annotations,
            )
            .await
            .unwrap();
            let stored = db.find_entry_by_id("entry").await.unwrap().unwrap();
            assert_eq!(stored.imported_at, expected.unwrap_or_default());
            assert!(stored.vector.is_some());
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert!(sink.articles.is_empty());
        }
    }

    #[tokio::test]
    async fn recovery_detects_color_changes_and_removal_without_content_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = library::entry_path(dir.path(), "entry");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: Saved\ncolor: blue\n---\n\nBody\n",
        )
        .unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let article = read_article(dir.path(), "entry").await.unwrap();
        db.upsert(EmbeddingEntry::from_article(
            &article,
            Some(vec![0.1; 384]),
            Vec::new(),
        ))
        .await
        .unwrap();
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        for color in [Some("green"), None] {
            let current = std::fs::read_to_string(&path).unwrap();
            let updated =
                crate::md::patch_document(&current, &[("color", serde_json::json!(color))], None)
                    .unwrap();
            std::fs::write(&path, updated).unwrap();
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert_eq!(sink.articles, ["entry"]);
            let article = read_article(dir.path(), "entry").await.unwrap();
            crate::embeddings::reconcile_entry(
                &article,
                &db,
                &events,
                &flume::unbounded().0,
                &annotations,
            )
            .await
            .unwrap();
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(dir.path(), &db, &mut sink, None)
                .await
                .unwrap();
            assert!(sink.articles.is_empty());
            assert_eq!(
                db.find_entry_by_id("entry").await.unwrap().unwrap().color,
                color.unwrap_or("")
            );
        }
    }

    #[tokio::test]
    async fn recovery_detects_reading_state_drift_without_content_or_annotation_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = library::entry_path(dir.path(), "entry");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: Saved\nis_unread: true\n---\n\nBody\n",
        )
        .unwrap();
        let article = read_article(dir.path(), "entry").await.unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        let mut row = EmbeddingEntry::from_article(&article, Some(vec![0.1; 384]), Vec::new());
        row.is_unread = false;
        db.upsert(row).await.unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        assert_eq!(sink.articles, vec!["entry"]);
        let (tx, _) = flume::unbounded();
        let (annotation_tx, _) = flume::unbounded();
        crate::embeddings::reconcile_entry(
            &article,
            &db,
            &tx,
            &flume::unbounded().0,
            &annotation_tx,
        )
        .await
        .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        scan_library(dir.path(), &db, &mut sink, None)
            .await
            .unwrap();
        assert!(sink.articles.is_empty());
    }

    /// A crash-stranded comment edit: the `.md`'s annotation comment diverged from the stored row
    /// while ids and the entry body are unchanged. The walk must stream the article (the embed
    /// pass heals it); once the stored checksum matches the `.md` again, the walk streams
    /// nothing.
    #[tokio::test]
    async fn stale_annotation_checksum_streams_the_article() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();

        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &std::collections::HashMap::new(),
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        add_annotation(
            lib,
            "abcdef123456",
            Annotation {
                tag_ids: Default::default(),
                tags: vec![],
                id: "a1".to_string(),
                title: "highlighted".to_string(),
                reference: "abcdef123456".to_string(),
                text: vec!["highlighted".to_string()],
                occurrence: vec![0],
                color: "yellow".to_string(),
                comment: Some("the edited comment".to_string()),
                created_at: String::new(),
            },
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(lib, "abcdef123456").await.unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(lib))
            .await
            .unwrap();
        // Entry row fully current: correct checksum, vector present, membership recorded.
        let mut entry_row =
            EmbeddingEntry::from_article(&article, Some(vec![0.5f32; 384]), Vec::new());
        entry_row.entities = vec!["a1".to_string()];
        db.upsert(entry_row).await.unwrap();
        // Annotation row: vector present, membership matching — only the checksum is stale.
        db.upsert(annotation_row(&article.annotations[0], "stale"))
            .await
            .unwrap();

        let mut sink = CollectingSink { articles: vec![] };
        scan_library(lib, &db, &mut sink, None).await.unwrap();
        assert_eq!(sink.articles, vec!["abcdef123456".to_string()]);

        // Healed row → clean walk streams nothing.
        db.upsert(annotation_row(
            &article.annotations[0],
            &annotation_checksum(&article.annotations[0]),
        ))
        .await
        .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        scan_library(lib, &db, &mut sink, None).await.unwrap();
        assert_eq!(sink.articles, Vec::<String>::new());
    }

    #[tokio::test]
    async fn favorite_only_drift_is_corrected_without_content_changes() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &Default::default(),
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(lib, "abcdef123456").await.unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(lib))
            .await
            .unwrap();
        db.upsert(EmbeddingEntry::from_article(
            &article,
            Some(vec![0.5; 384]),
            Vec::new(),
        ))
        .await
        .unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(lib),
            crate::library::acquire_lock(&LibraryLocation::local(lib)).unwrap(),
        );
        writer
            .organize_favorites(crate::favorites::FavoriteEdit::CreateGroup {
                id: "group".into(),
                title: "Group".into(),
                parent: None,
            })
            .await
            .unwrap();
        for favorited in [true, false] {
            writer
                .set_favorite(
                    crate::favorites::FavoriteTarget::Entry {
                        id: article.meta.id.clone(),
                    },
                    favorited,
                )
                .await
                .unwrap();
            if favorited {
                writer
                    .organize_favorites(crate::favorites::FavoriteEdit::Move {
                        node: crate::favorites::FavoriteNodeRef::Target(
                            crate::favorites::FavoriteTarget::Entry {
                                id: article.meta.id.clone(),
                            },
                        ),
                        parent: Some("group".into()),
                    })
                    .await
                    .unwrap();
            }
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(lib, &db, &mut sink, None).await.unwrap();
            assert_eq!(sink.articles, vec![article.meta.id.clone()]);
            let current = read_article(lib, &article.meta.id).await.unwrap();
            let (unread, _) = flume::unbounded();
            let (bookmarked, _) = flume::unbounded();
            let (annotations, _) = flume::unbounded();
            crate::embeddings::pipeline::reconcile_entry(
                &current,
                &db,
                &unread,
                &bookmarked,
                &annotations,
            )
            .await
            .unwrap();
            let row = db
                .find_entry_by_id(&article.meta.id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(row.is_favorite, favorited);
            assert_eq!(row.vector, Some(vec![0.5; 384]));
            let favorites = db.filter_favorite_entries().await.unwrap();
            assert_eq!(favorites.len(), usize::from(favorited));
            if favorited {
                assert!(favorites[0].is_favorite);
            }
            let mut sink = CollectingSink { articles: vec![] };
            scan_library(lib, &db, &mut sink, None).await.unwrap();
            assert!(sink.articles.is_empty());
        }
        let other = tempfile::tempdir().unwrap();
        assert!(
            EmbeddingsDb::open(&LibraryLocation::local(other.path()))
                .await
                .unwrap()
                .filter_favorite_entries()
                .await
                .unwrap()
                .is_empty()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn recovery_tracks_metadata_only_pdfs_and_withholds_deletes_on_scan_error() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let url = "https://example.org/paper";
        let id = crate::util::url_hash12(url);
        crate::persistence::pdfs::save(
            library,
            url,
            Some(b"%PDF-paper".to_vec()),
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut sink = CollectingSink { articles: vec![] };
        scan_library(library, &db, &mut sink, None).await.unwrap();
        assert_eq!(sink.articles, [id.clone()]);

        let article = read_article(library, &id).await.unwrap();
        db.upsert(EmbeddingEntry::from_article(&article, None, Vec::new()))
            .await
            .unwrap();
        sink.articles.clear();
        let residue = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert_eq!(sink.articles, [id.clone()]);
        db.upsert(EmbeddingEntry::from_article(
            &article,
            Some(vec![0.5; 384]),
            Vec::new(),
        ))
        .await
        .unwrap();
        sink.articles.clear();
        scan_library(library, &db, &mut sink, None).await.unwrap();
        assert!(sink.articles.is_empty());
        assert!(residue.to_delete.is_empty());

        let root = crate::library::pdfs_dir(library);
        std::fs::rename(&root, dir.path().join("unavailable")).unwrap();
        let missing = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert_eq!(missing.to_delete, [id]);

        std::fs::write(root, []).unwrap();
        let unreadable = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert!(unreadable.to_delete.is_empty());
    }

    /// The regression guard: when the entries directory cannot be read (e.g. macOS TCC denying a
    /// bundled app access to the library), recovery must NOT read that as "the library is empty"
    /// and delete every mirror row. An unreadable source withholds all deletes.
    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_library_withholds_deletes() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();

        // A populated DB whose backing `.md` is on disk (not deleted) but about to be unreadable.
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &std::collections::HashMap::new(),
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(lib, "abcdef123456").await.unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(lib))
            .await
            .unwrap();
        db.upsert(EmbeddingEntry::from_article(
            &article,
            Some(vec![0.5f32; 384]),
            Vec::new(),
        ))
        .await
        .unwrap();

        // Deny enumeration on the entries dir so the walk cannot observe the source.
        let fixture = crate::library::entry_path(lib, "fixture");
        let entries = fixture.parent().unwrap();
        let original = std::fs::metadata(&entries).unwrap().permissions();
        std::fs::set_permissions(&entries, std::fs::Permissions::from_mode(0o000)).unwrap();

        // A root test runner bypasses chmod; without an enforced denial there is nothing to assert.
        if tokio::fs::read_dir(&entries).await.is_ok() {
            std::fs::set_permissions(&entries, original).unwrap();
            return;
        }

        let mut sink = CollectingSink { articles: vec![] };
        let residue = scan_library(lib, &db, &mut sink, None).await.unwrap();

        // Restore before asserting so the tempdir stays cleanable even on failure.
        std::fs::set_permissions(&entries, original).unwrap();

        assert!(!residue.complete);
        assert!(
            residue.to_delete.is_empty(),
            "an unreadable library must not authorize deletes, got: {:?}",
            residue.to_delete
        );
    }
}

#[cfg(test)]
mod tag_tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        embeddings::{EmbeddingEntry, reconcile_entry},
        library_writer::LibraryWriter,
    };
    #[derive(Default)]
    struct Sink {
        articles: Vec<Article>,
    }
    impl CorrectionSink for Sink {
        fn topic(&mut self, _: crate::types::Topic) {}
        fn entry(&mut self, _: crate::types::Entry) {}
        fn article(
            &mut self,
            article: Article,
            _tag_ids: Vec<String>,
            _annotation_tag_ids: crate::tags::AnnotationTagIds,
        ) {
            self.articles.push(article);
        }
    }
    #[tokio::test]
    async fn tag_only_drift_discovers_definitions_and_preserves_vectors_on_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        tokio::fs::create_dir(library::entry_path(dir.path(), "fixture").parent().unwrap())
            .await
            .unwrap();
        let path = library::entry_path(dir.path(), "entry");
        let document = |tags: &str| {
            format!(
                "---\nsource: https://example.org/a\ntitle: Article\ntags: [{tags}]\ncustom: preserved\n---\n\nBody\n"
            )
        };
        tokio::fs::write(&path, document("Research")).await.unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let mut db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let mut sink = Sink::default();
        scan_library(dir.path(), &db, &mut sink, Some(&writer))
            .await
            .unwrap();
        assert_eq!(sink.articles.len(), 1);
        assert_eq!(
            sink.articles[0].meta.tags,
            crate::domain::TagValues::Known(vec!["Research".into()])
        );
        let mut row =
            EmbeddingEntry::from_article(&sink.articles[0], Some(vec![0.5; 384]), Vec::new());
        row.tags = crate::tags::Tags::read(dir.path())
            .await
            .unwrap()
            .resolver()
            .resolve(&["Research".into()])
            .unwrap();
        db.upsert(row).await.unwrap();
        sink.articles.clear();
        scan_library(dir.path(), &db, &mut sink, Some(&writer))
            .await
            .unwrap();
        assert!(sink.articles.is_empty());
        tokio::fs::write(&path, document("Other")).await.unwrap();
        scan_library(dir.path(), &db, &mut sink, Some(&writer))
            .await
            .unwrap();
        assert_eq!(sink.articles.len(), 1);
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(
            &sink.articles[0],
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
        )
        .await
        .unwrap();
        let row = db.find_entry_by_id("entry").await.unwrap().unwrap();
        let definitions = crate::tags::Tags::read(dir.path()).await.unwrap();
        assert_eq!(
            row.tags,
            definitions.resolver().resolve(&["Other".into()]).unwrap()
        );
        assert_eq!(row.vector, Some(vec![0.5; 384]));
        assert_eq!(
            tokio::fs::read_to_string(&path).await.unwrap(),
            document("Other").replacen("---\n", "---\nid: \"entry\"\n", 1)
        );
        db.replace_documents_table().await.unwrap();
        sink.articles.clear();
        scan_library(dir.path(), &db, &mut sink, Some(&writer))
            .await
            .unwrap();
        reconcile_entry(
            &sink.articles[0],
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
        )
        .await
        .unwrap();
        assert_eq!(
            db.find_entry_by_id("entry").await.unwrap().unwrap().tags,
            row.tags
        );
        assert_eq!(
            crate::tags::Tags::read(dir.path()).await.unwrap(),
            definitions
        );
        writer.shutdown().await;
    }
    #[tokio::test]
    async fn tag_unknown_discovery_requires_writer_and_does_not_write_on_readonly_path() {
        let dir = tempfile::tempdir().unwrap();
        tokio::fs::create_dir(library::entry_path(dir.path(), "fixture").parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(
            library::entry_path(dir.path(), "entry"),
            "---\nsource: https://example.org/a\ntags: [Unknown]\n---\nBody",
        )
        .await
        .unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        assert!(
            scan_library(dir.path(), &db, &mut Sink::default(), None)
                .await
                .is_err()
        );
        assert!(!library::tags_path(dir.path()).exists());
    }
}

#[cfg(test)]
mod trash_recovery_tests {
    use super::*;
    use crate::embeddings::pipeline::reconcile_entry;
    use crate::library::LibraryLocation;

    #[derive(Default)]
    struct Articles(Vec<Article>);

    impl CorrectionSink for Articles {
        fn topic(&mut self, _: crate::types::Topic) {}
        fn entry(&mut self, _: crate::types::Entry) {}

        fn article(&mut self, article: Article, _: Vec<String>, _: crate::tags::AnnotationTagIds) {
            self.0.push(article);
        }
    }

    #[tokio::test]
    async fn recovery_discovers_articles_already_in_trash_and_corrects_drift() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let path = library::entry_path(&library::trash_dir(library), "saved");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nid: saved\nsource: https://example.org/saved\ntitle: Saved\n---\nSome text",
        )
        .unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut sink = Articles::default();
        let residue = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert!(residue.complete);
        let [article] = &sink.0[..] else {
            panic!("expected one article from Trash");
        };
        assert!(article.meta.is_trashed);
        let mut stale = article.clone();
        stale.meta.is_trashed = false;
        let (unread, _) = flume::unbounded();
        let (bookmarked, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        reconcile_entry(&stale, &db, &unread, &bookmarked, &annotations)
            .await
            .unwrap();

        sink.0.clear();
        let residue = scan_library(library, &db, &mut sink, None).await.unwrap();
        assert!(residue.to_delete.is_empty());
        assert!(
            db.find_entry_by_id("saved")
                .await
                .unwrap()
                .unwrap()
                .is_trashed
        );
        assert!(db.list_entries().await.unwrap().is_empty());
    }
}
