use super::*;

pub(super) enum Op {
    RemoveUnreferencedFavicons {
        generation: u64,
        referenced: HashSet<String>,
        candidates: Option<HashSet<String>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetDocumentIndexing {
        version: crate::library::LibraryVersion,
        enabled: bool,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetReadingHistory {
        version: crate::library::LibraryVersion,
        enabled: bool,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    RecordHistoryVisit {
        entry_id: String,
        visited_at: chrono::DateTime<chrono::Utc>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    RemoveHistoryVisits {
        entry_id: String,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    ClearReadingHistory {
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    EditHistoryNavigation {
        edit: crate::library::reading_history::navigation::NavigationEdit,
        resp: oneshot::Sender<
            Result<
                Option<crate::library::reading_history::navigation::NavigationPosition>,
                WriterError,
            >,
        >,
    },
    RepairIdentity {
        path: PathBuf,
        kind: crate::persistence::identity::Record,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    CreateTag {
        name: String,
        resp: oneshot::Sender<Result<crate::tags::TagCreation, WriterError>>,
    },
    MutateTags {
        mutation: crate::tags::Mutation,
        generations: Arc<std::sync::Mutex<HashMap<String, u64>>>,
        updates: flume::Sender<Result<crate::tags::TagSnapshot, WriterError>>,
        resp: oneshot::Sender<Result<crate::tags::Tags, WriterError>>,
    },
    ResolveEntityTags {
        id: String,
        resp: oneshot::Sender<Result<(crate::tags::Tags, Vec<String>), WriterError>>,
    },
    #[cfg(test)]
    DiscoverTags {
        names: Vec<String>,
        resp: oneshot::Sender<Result<crate::tags::Tags, WriterError>>,
    },
    EditSmartFolder {
        edit: crate::smart_folders::SmartFolderEdit,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    ResumeSmartFolders {
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    OrganizePins {
        edit: crate::pins::PinEdit,
        resp: oneshot::Sender<Result<crate::pins::Pins, WriterError>>,
    },
    MergeTagPins {
        source: String,
        destination: String,
        survivor: String,
        resp: oneshot::Sender<Result<crate::pins::Pins, WriterError>>,
    },
    RemoveDeletedPins {
        ids: Arc<HashSet<String>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetPin {
        target: crate::pins::PinTarget,
        pinned: bool,
        placement: Option<crate::pins::PinPlacement>,
        resp: oneshot::Sender<Result<crate::pins::Pins, WriterError>>,
    },
    RecoverImages {
        id: String,
        recovery: crate::persistence::image_recovery::ImageRecovery,
        data: std::collections::HashMap<String, String>,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    RepairSummary {
        id: String,
        summary: String,
        resp: oneshot::Sender<Result<bool, WriterError>>,
    },
    EnsureHistoryPdfIdentity {
        url: String,
        resp: oneshot::Sender<Result<Option<String>, WriterError>>,
    },
    SavePdf {
        url: String,
        bytes: Option<Vec<u8>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SaveArticle {
        id: String,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        favicon: Option<String>,
        markdown: String,
        /// `url → data:` for the images the loader fetched, so the persistence
        /// layer can write local image files.
        url_data: std::collections::HashMap<String, String>,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    AddAnnotation {
        article_id: String,
        annotation: Annotation,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    ReplaceAnnotation {
        article_id: String,
        old_id: String,
        annotation: Annotation,
        preserve_note: bool,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    SetAnnotationNote {
        article_id: String,
        annotation_id: String,
        note: String,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    RemoveAnnotation {
        article_id: String,
        annotation_id: String,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    PatchTagLabels {
        id: String,
        old_names: Vec<String>,
        new_name: Option<String>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    ResolveAnnotationTags {
        id: String,
        resp: oneshot::Sender<
            Result<
                (
                    crate::tags::Tags,
                    Vec<Annotation>,
                    crate::tags::AnnotationTagIds,
                ),
                WriterError,
            >,
        >,
    },
    SetAnnotationTag {
        article_id: String,
        annotation_id: String,
        tag_id: String,
        assigned: bool,
        resp: oneshot::Sender<Result<crate::tags::AnnotationTagChange, WriterError>>,
    },
    SetEntryTag {
        id: String,
        tag_id: String,
        assigned: bool,
        resp: oneshot::Sender<Result<crate::tags::EntryTagChange, WriterError>>,
    },
    SetEntryUnread {
        id: String,
        is_unread: bool,
        resp: oneshot::Sender<Result<Entry, WriterError>>,
    },
    BeginTrashDeletion {
        id: String,
        resp: oneshot::Sender<Result<crate::library::trash::PendingDeletion, WriterError>>,
    },
    FinishTrashDeletion {
        id: String,
        retire: bool,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    RemoveDeletedArticleReferences {
        topic_id: String,
        article_ids: Arc<std::collections::HashSet<String>>,
        annotation_ids: Arc<std::collections::HashSet<String>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    MoveArticle {
        id: String,
        to_trash: bool,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetArticleNote {
        id: String,
        note: Option<String>,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    SetEntryColor {
        id: String,
        color: Option<String>,
        resp: oneshot::Sender<Result<Entry, WriterError>>,
    },
    /// Bookmark an entry — the bookmark-import path — deciding existing-vs-new INSIDE the
    /// entry lane so a concurrent create (a feed carrying the same URL) cannot slip between
    /// the check and the write and cause the bookmark color to be silently dropped. If the
    /// entry exists, the bookmark color is ensured; otherwise a read (already-read) entry is
    /// created carrying the color.
    BookmarkEntry {
        url: String,
        title: String,
        created_at: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        color: Option<String>,
        resp: oneshot::Sender<Result<BookmarkOutcome, WriterError>>,
    },
    SaveTopic {
        id: String,
        title: String,
        description: String,
        threshold: Option<f32>,
        entities: Vec<Reference>,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    CreateTopicWithMember {
        id: String,
        title: String,
        description: String,
        threshold: Option<f32>,
        entity: Reference,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    /// Edits a topic's metadata without touching its member references. The existing
    /// items are re-read and written back inside the topic's lane, so a
    /// concurrent item add/remove cannot be lost.
    EditTopicMeta {
        id: String,
        title: String,
        description: String,
        threshold: Option<f32>,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    DeleteTopic {
        id: String,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    AddTopicEntity {
        topic_id: String,
        entity: Reference,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    ReplaceTopicEntity {
        topic_id: String,
        old_id: String,
        entity: Reference,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    RemoveTopicEntity {
        topic_id: String,
        entity_id: String,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    UpdateFeedSettings {
        id: String,
        title: String,
        article_view: Option<crate::types::ArticleView>,
        unread: HashSet<String>,
        resp: oneshot::Sender<Result<Feed, WriterError>>,
    },
    RemoveFeed {
        id: String,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    /// Create-if-absent one feed entry, keyed to that ENTRY's lane (not the feed's), so the
    /// existence check and the write are atomic against every other write to the same entry
    /// file — a second feed carrying the same entry, or a user's mark-read on it. `None`
    /// means the entry already existed (left untouched); `Some` is the created Article.
    MarkFeedArticlesDeleted {
        id: String,
        urls: Arc<std::collections::HashSet<String>>,
        revision: Arc<std::sync::atomic::AtomicU64>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    WriteFeedEntry {
        suppression: Option<Arc<FeedSuppression>>,
        revision: Arc<std::sync::atomic::AtomicU64>,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        resp: oneshot::Sender<Result<Option<Article>, WriterError>>,
    },
    /// Write a feed's `.atom` (feed lane). Submitted by the orchestration only AFTER every
    /// `WriteFeedEntry` for the feed has completed, preserving the entries-before-atom
    /// ordering invariant across the per-entry lanes. `require_exists` gates the write on
    /// the feed still being present (a refresh must not resurrect a feed the user removed
    /// during the network fetch); it is `false` for `add_feed`, which creates the feed. The
    /// existence check and the write are atomic on the feed lane, serialized against
    /// `remove_feed`.
    WriteFeedAtom {
        id: String,
        atom: Box<Atom>,
        require_exists: bool,
        resp: oneshot::Sender<Result<Option<Atom>, WriterError>>,
    },
}

impl Op {
    /// The serialization lane: one per target file. Kind-prefixed so an entry and a
    /// topic sharing an id string can never collide onto one lane.
    pub(super) fn lane_key(&self) -> String {
        match self {
            Op::RemoveUnreferencedFavicons { .. } => "favicons".into(),
            Op::SetDocumentIndexing { .. } | Op::SetReadingHistory { .. } => "manifest".into(),
            Op::RecordHistoryVisit { .. }
            | Op::RemoveHistoryVisits { .. }
            | Op::ClearReadingHistory { .. }
            | Op::EditHistoryNavigation { .. } => "manifest".into(),
            Op::RepairIdentity { path, kind, .. } => kind.lane(path),
            #[cfg(test)]
            Op::DiscoverTags { .. } => "tags".into(),
            Op::ResolveEntityTags { .. }
            | Op::ResolveAnnotationTags { .. }
            | Op::CreateTag { .. }
            | Op::MutateTags { .. } => "tags".into(),
            // Smart Folder creation and removal write both stores.
            Op::EditSmartFolder { .. }
            | Op::ResumeSmartFolders { .. }
            | Op::RemoveDeletedPins { .. }
            | Op::MergeTagPins { .. }
            | Op::SetPin { .. }
            | Op::OrganizePins { .. } => "pins".into(),
            Op::RecoverImages { id, .. }
            | Op::RepairSummary { id, .. }
            | Op::SaveArticle { id, .. }
            | Op::AddAnnotation { article_id: id, .. }
            | Op::ReplaceAnnotation { article_id: id, .. }
            | Op::SetAnnotationNote { article_id: id, .. }
            | Op::RemoveAnnotation { article_id: id, .. }
            | Op::PatchTagLabels { id, .. }
            | Op::SetAnnotationTag { article_id: id, .. }
            | Op::SetEntryTag { id, .. }
            | Op::SetEntryUnread { id, .. }
            | Op::BeginTrashDeletion { id, .. }
            | Op::FinishTrashDeletion { id, .. }
            | Op::MoveArticle { id, .. }
            | Op::SetArticleNote { id, .. }
            | Op::SetEntryColor { id, .. } => format!("entry/{id}"),
            Op::SavePdf { url, .. }
            | Op::EnsureHistoryPdfIdentity { url, .. }
            | Op::BookmarkEntry { url, .. }
            | Op::WriteFeedEntry { url, .. } => {
                // Same id the persistence layer derives, so this shares the entry's lane.
                let id = crate::util::normalize_url(url)
                    .map(|u| crate::util::url_hash12(&u))
                    .unwrap_or_else(|_| url.clone());
                format!("entry/{id}")
            }
            Op::SaveTopic { id, .. }
            | Op::CreateTopicWithMember { id, .. }
            | Op::EditTopicMeta { id, .. }
            | Op::DeleteTopic { id, .. }
            | Op::AddTopicEntity { topic_id: id, .. }
            | Op::ReplaceTopicEntity { topic_id: id, .. }
            | Op::RemoveDeletedArticleReferences { topic_id: id, .. }
            | Op::RemoveTopicEntity { topic_id: id, .. } => format!("topic/{id}"),
            Op::UpdateFeedSettings { id, .. }
            | Op::MarkFeedArticlesDeleted { id, .. }
            | Op::RemoveFeed { id, .. }
            | Op::WriteFeedAtom { id, .. } => format!("feed/{id}"),
        }
    }

    /// Short name for shutdown-drop logging.
    pub(super) fn label(&self) -> &'static str {
        match self {
            Op::RemoveUnreferencedFavicons { .. } => "remove_unreferenced_favicons",
            Op::SetDocumentIndexing { .. } => "set_document_indexing",
            Op::SetReadingHistory { .. } => "set_reading_history",
            Op::RecordHistoryVisit { .. } => "record_history_visit",
            Op::RemoveHistoryVisits { .. } => "remove_history_visits",
            Op::ClearReadingHistory { .. } => "clear_reading_history",
            Op::EditHistoryNavigation { .. } => "edit_history_navigation",
            Op::RepairIdentity { .. } => "repair_identity",
            Op::CreateTag { .. } => "create_tag",
            Op::MutateTags { .. } => "mutate_tags",
            Op::ResolveEntityTags { .. } => "resolve_entry_tags",
            Op::ResolveAnnotationTags { .. } => "resolve_annotation_tags",
            #[cfg(test)]
            Op::DiscoverTags { .. } => "discover_tags",
            Op::EditSmartFolder { .. } => "edit_smart_folder",
            Op::ResumeSmartFolders { .. } => "resume_smart_folders",
            Op::OrganizePins { .. } => "organize_pins",
            Op::RemoveDeletedPins { .. } => "remove_deleted_pins",
            Op::MergeTagPins { .. } => "merge_tag_pins",
            Op::SetPin { .. } => "set_pin",
            Op::RecoverImages { .. } => "recover_images",
            Op::RepairSummary { .. } => "repair_summary",
            Op::EnsureHistoryPdfIdentity { .. } => "ensure_history_pdf_identity",
            Op::SavePdf { .. } => "save_pdf",
            Op::SaveArticle { .. } => "save_article",
            Op::AddAnnotation { .. } => "add_annotation",
            Op::ReplaceAnnotation { .. } => "replace_annotation",
            Op::SetAnnotationNote { .. } => "set_annotation_note",
            Op::RemoveAnnotation { .. } => "remove_annotation",
            Op::PatchTagLabels { .. } => "patch_tag_labels",
            Op::SetEntryTag { .. } => "set_entry_tag",
            Op::SetAnnotationTag { .. } => "set_annotation_tag",
            Op::SetEntryUnread { .. } => "set_entry_unread",
            Op::BeginTrashDeletion { .. } => "begin_trash_deletion",
            Op::FinishTrashDeletion { .. } => "finish_trash_deletion",
            Op::RemoveDeletedArticleReferences { .. } => "remove_deleted_article_references",
            Op::MoveArticle { .. } => "move_article",
            Op::SetArticleNote { .. } => "set_article_note",
            Op::SetEntryColor { .. } => "set_entry_color",
            Op::BookmarkEntry { .. } => "bookmark_entry",
            Op::SaveTopic { .. } => "save_topic",
            Op::CreateTopicWithMember { .. } => "create_topic_with_member",
            Op::EditTopicMeta { .. } => "edit_topic_meta",
            Op::DeleteTopic { .. } => "delete_topic",
            Op::AddTopicEntity { .. } => "add_topic_entity",
            Op::ReplaceTopicEntity { .. } => "replace_topic_entity",
            Op::RemoveTopicEntity { .. } => "remove_topic_entity",
            Op::UpdateFeedSettings { .. } => "update_feed_settings",
            Op::RemoveFeed { .. } => "remove_feed",
            Op::MarkFeedArticlesDeleted { .. } => "mark_feed_article_deleted",
            Op::WriteFeedEntry { .. } => "write_feed_entry",
            Op::WriteFeedAtom { .. } => "write_feed_atom",
        }
    }

    /// Refuse without executing, answering the caller with `error`.
    pub(super) fn refuse(self, error: fn() -> WriterError) {
        match self {
            Op::RemoveDeletedPins { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveUnreferencedFavicons { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetDocumentIndexing { resp, .. } | Op::SetReadingHistory { resp, .. } => {
                drop(resp.send(Err(error())))
            }
            Op::RecordHistoryVisit { resp, .. }
            | Op::RemoveHistoryVisits { resp, .. }
            | Op::ClearReadingHistory { resp } => drop(resp.send(Err(error()))),
            Op::EditHistoryNavigation { resp, .. } => drop(resp.send(Err(error()))),
            Op::RepairIdentity { resp, .. } => drop(resp.send(Err(error()))),
            Op::CreateTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::MutateTags { resp, .. } => drop(resp.send(Err(error()))),
            Op::ResolveAnnotationTags { resp, .. } => drop(resp.send(Err(error()))),
            Op::ResolveEntityTags { resp, .. } => drop(resp.send(Err(error()))),
            #[cfg(test)]
            Op::DiscoverTags { resp, .. } => drop(resp.send(Err(error()))),
            Op::EditSmartFolder { resp, .. } | Op::ResumeSmartFolders { resp } => {
                drop(resp.send(Err(error())))
            }
            Op::SetPin { resp, .. }
            | Op::OrganizePins { resp, .. }
            | Op::MergeTagPins { resp, .. } => drop(resp.send(Err(error()))),
            Op::RepairSummary { resp, .. } => drop(resp.send(Err(error()))),
            Op::EnsureHistoryPdfIdentity { resp, .. } => drop(resp.send(Err(error()))),
            Op::SavePdf { resp, .. } => drop(resp.send(Err(error()))),
            Op::RecoverImages { resp, .. } | Op::SaveArticle { resp, .. } => {
                drop(resp.send(Err(error())))
            }
            Op::AddAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::ReplaceAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetAnnotationNote { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::PatchTagLabels { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetAnnotationTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryUnread { resp, .. } => drop(resp.send(Err(error()))),
            Op::BeginTrashDeletion { resp, .. } => drop(resp.send(Err(error()))),
            Op::FinishTrashDeletion { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveDeletedArticleReferences { resp, .. } => drop(resp.send(Err(error()))),
            Op::MoveArticle { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetArticleNote { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryColor { resp, .. } => drop(resp.send(Err(error()))),
            Op::BookmarkEntry { resp, .. } => drop(resp.send(Err(error()))),
            Op::SaveTopic { resp, .. } => drop(resp.send(Err(error()))),
            Op::CreateTopicWithMember { resp, .. } => drop(resp.send(Err(error()))),
            Op::DeleteTopic { resp, .. } => drop(resp.send(Err(error()))),
            Op::EditTopicMeta { resp, .. } => drop(resp.send(Err(error()))),
            Op::AddTopicEntity { resp, .. } => drop(resp.send(Err(error()))),
            Op::ReplaceTopicEntity { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveTopicEntity { resp, .. } => drop(resp.send(Err(error()))),
            Op::UpdateFeedSettings { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveFeed { resp, .. } => drop(resp.send(Err(error()))),
            Op::MarkFeedArticlesDeleted { resp, .. } => drop(resp.send(Err(error()))),
            Op::WriteFeedEntry { resp, .. } => drop(resp.send(Err(error()))),
            Op::WriteFeedAtom { resp, .. } => drop(resp.send(Err(error()))),
        }
    }

    /// Execute against `library_dir` and deliver the result through the responder.
    /// Runs inside the op's lane: nothing else touches this file concurrently.
    pub(super) async fn execute(
        self,
        library_dir: &std::path::Path,
        token: WriteToken,
        favicon_writes: &FaviconWrites,
    ) {
        match self {
            Op::RemoveUnreferencedFavicons {
                generation,
                referenced,
                candidates,
                resp,
            } => {
                let result = async {
                    let Ok(_exclusive) = favicon_writes.saves.try_write() else {
                        return Ok(());
                    };
                    if favicon_writes.generation.load(Ordering::Relaxed) == generation {
                        crate::persistence::images::remove_unreferenced_favicons(
                            library_dir,
                            &referenced,
                            candidates.as_ref(),
                            token,
                        )
                        .await?;
                    }
                    Ok(())
                }
                .await;
                let _ = resp.send(result);
            }
            Op::SetDocumentIndexing {
                version,
                enabled,
                resp,
            } => {
                let result = crate::library::LibraryManifest::set_document_indexing(
                    library_dir,
                    version,
                    enabled,
                    token,
                );
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::SetReadingHistory {
                version,
                enabled,
                resp,
            } => {
                let result = crate::library::LibraryManifest::set_reading_history(
                    library_dir,
                    version,
                    enabled,
                    token,
                );
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::RecordHistoryVisit {
                entry_id,
                visited_at,
                resp,
            } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::record_visit(
                        &library_dir,
                        &entry_id,
                        visited_at,
                        token,
                    )
                })
                .await
                .map_err(std::io::Error::other)
                .map_err(EntryError::from)
                .map_err(WriterError::from)
                .and_then(|result| result);
                let _ = resp.send(result);
            }
            Op::RemoveHistoryVisits { entry_id, resp } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::remove_visits(&library_dir, &entry_id, token)
                })
                .await
                .map_err(std::io::Error::other)
                .map_err(EntryError::from)
                .and_then(|result| result)
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::ClearReadingHistory { resp } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::clear(&library_dir, token)
                })
                .await
                .map_err(std::io::Error::other)
                .and_then(|result| result)
                .map_err(EntryError::from)
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::EditHistoryNavigation { edit, resp } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::navigation::edit(&library_dir, edit, token)
                })
                .await
                .map_err(std::io::Error::other)
                .map_err(EntryError::from)
                .map_err(WriterError::from)
                .and_then(|result| result);
                let _ = resp.send(result);
            }
            Op::RepairIdentity { path, kind, resp } => {
                let _ = resp.send(
                    crate::persistence::identity::repair(library_dir, &path, kind, token).await,
                );
            }
            Op::CreateTag { name, resp } => {
                let result = crate::tags::Tags::create_write(library_dir, &name, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::MutateTags {
                mutation,
                resp,
                updates,
                generations,
            } => {
                let notify = matches!(
                    mutation,
                    crate::tags::Mutation::Rename { .. }
                        | crate::tags::Mutation::Delete { .. }
                        | crate::tags::Mutation::Merge { .. }
                        | crate::tags::Mutation::Finish { .. }
                );
                let started = if let crate::tags::Mutation::Rename { id, .. } = &mutation {
                    Some(id.clone())
                } else {
                    None
                };
                let result = crate::tags::Tags::mutate_write(library_dir, mutation, token)
                    .await
                    .map_err(WriterError::from);
                if let Ok(store) = &result {
                    if let Some(id) = started {
                        *generations.lock().unwrap().entry(id).or_default() += 1;
                    }
                    if notify {
                        let _ = updates.send(Ok(store.snapshot()));
                    }
                }
                let _ = resp.send(result);
            }
            Op::ResolveAnnotationTags { id, resp } => {
                let result = async {
                    let article = articles::read_article(library_dir, &id).await?;
                    let labels: Vec<_> = article
                        .annotations
                        .iter()
                        .flat_map(|a| a.tags.iter().cloned())
                        .collect();
                    let store =
                        crate::tags::Tags::discover_entry_write(library_dir, &id, &labels, token)
                            .await?;
                    let resolver = store.resolver();
                    let ids = article
                        .annotations
                        .iter()
                        .map(|a| Ok((a.id.clone(), resolver.resolve(&a.tags)?)))
                        .collect::<Result<_, crate::tags::TagsError>>()?;
                    Ok((store, article.annotations, ids))
                }
                .await;
                let _ = resp.send(result);
            }
            Op::ResolveEntityTags { id, resp } => {
                let result = async {
                    let names = entries::read_entry_tags(library_dir, &id).await?;
                    let store =
                        crate::tags::Tags::discover_entry_write(library_dir, &id, &names, token)
                            .await?;
                    let ids = store.resolver().resolve(&names)?;
                    Ok((store, ids))
                }
                .await;
                let _ = resp.send(result);
            }
            #[cfg(test)]
            Op::DiscoverTags { names, resp } => {
                let result = crate::tags::Tags::discover_write(library_dir, &names, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::EditSmartFolder { edit, resp } => {
                let result = crate::smart_folders::edit(library_dir, edit, token).await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::ResumeSmartFolders { resp } => {
                let result = crate::smart_folders::resume(library_dir, token).await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::OrganizePins { edit, resp } => {
                let result = crate::pins::Pins::organize(library_dir, edit, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::MergeTagPins {
                source,
                destination,
                survivor,
                resp,
            } => {
                let result = crate::pins::Pins::merge_tag_pins(
                    library_dir,
                    &source,
                    &destination,
                    &survivor,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::RemoveDeletedPins { ids, resp } => {
                let result =
                    crate::pins::Pins::remove_deleted_entries(library_dir, &ids, token).await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::SetPin {
                target,
                pinned,
                placement,
                resp,
            } => {
                let result = crate::pins::Pins::set(library_dir, target, pinned, placement, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::RepairSummary { id, summary, resp } => {
                let result = crate::persistence::summary_repair::repair_summary(
                    library_dir,
                    &id,
                    &summary,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::EnsureHistoryPdfIdentity { url, resp } => {
                let result =
                    crate::persistence::pdfs::ensure_history_identity(library_dir, &url, token)
                        .await;
                let _ = resp.send(result);
            }
            Op::SavePdf { url, bytes, resp } => {
                let result = crate::persistence::pdfs::save(library_dir, &url, bytes, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::RecoverImages {
                id,
                recovery,
                data,
                resp,
            } => {
                let result = crate::persistence::image_recovery::apply(
                    library_dir,
                    &id,
                    recovery,
                    data,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::SaveArticle {
                id,
                url,
                title,
                published_at,
                updated_at,
                summary,
                favicon,
                markdown,
                url_data,
                resp,
            } => {
                let saving = favicon_writes.saves.read().await;
                favicon_writes.generation.fetch_add(1, Ordering::Relaxed);
                let r = articles::save_article(
                    library_dir,
                    &id,
                    &url,
                    &title,
                    published_at.as_deref(),
                    updated_at.as_deref(),
                    summary.as_deref(),
                    favicon.as_deref(),
                    &markdown,
                    &url_data,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let r = match r {
                    Ok(article) => {
                        crate::persistence::pdfs::remove_after_html(library_dir, &url, token)
                            .await
                            .map(|_| article)
                            .map_err(WriterError::from)
                    }
                    Err(error) => Err(error),
                };
                drop(saving);
                let _ = resp.send(r);
            }
            Op::AddAnnotation {
                article_id,
                annotation,
                resp,
            } => {
                let r = articles::add_annotation(library_dir, &article_id, annotation, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::ReplaceAnnotation {
                article_id,
                old_id,
                annotation,
                preserve_note,
                resp,
            } => {
                let r = articles::replace_annotation(
                    library_dir,
                    &article_id,
                    &old_id,
                    annotation,
                    preserve_note,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::SetAnnotationNote {
                article_id,
                annotation_id,
                note,
                resp,
            } => {
                let result = articles::set_annotation_note(
                    library_dir,
                    &article_id,
                    &annotation_id,
                    note,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::RemoveAnnotation {
                article_id,
                annotation_id,
                resp,
            } => {
                let r =
                    articles::remove_annotation(library_dir, &article_id, &annotation_id, token)
                        .await
                        .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::PatchTagLabels {
                id,
                old_names,
                new_name,
                resp,
            } => {
                let result = crate::tags::patch_file(
                    library_dir,
                    &id,
                    &old_names,
                    new_name.as_deref(),
                    token,
                )
                .await;
                let _ = resp.send(result);
            }
            Op::SetAnnotationTag {
                article_id,
                annotation_id,
                tag_id,
                assigned,
                resp,
            } => {
                let result = articles::set_annotation_tag(
                    library_dir,
                    &article_id,
                    &annotation_id,
                    &tag_id,
                    assigned,
                    token,
                )
                .await;
                let _ = resp.send(result);
            }
            Op::SetEntryTag {
                id,
                tag_id,
                assigned,
                resp,
            } => {
                let result =
                    entries::set_entry_tag(library_dir, &id, &tag_id, assigned, token).await;
                let _ = resp.send(result);
            }
            Op::SetEntryUnread {
                id,
                is_unread,
                resp,
            } => {
                let result = entries::set_entry_unread(library_dir, &id, is_unread, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::BeginTrashDeletion { id, resp } => {
                let result = crate::library::trash::begin_deletion(library_dir, &id, token).await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::FinishTrashDeletion { id, retire, resp } => {
                let result =
                    crate::library::trash::finish_deletion(library_dir, &id, retire, token).await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::RemoveDeletedArticleReferences {
                topic_id,
                article_ids,
                annotation_ids,
                resp,
            } => {
                let result = topics::remove_deleted_article_references(
                    library_dir,
                    &topic_id,
                    &article_ids,
                    &annotation_ids,
                    token,
                )
                .await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::MoveArticle { id, to_trash, resp } => {
                let _reference_change = favicon_writes.saves.read().await;
                favicon_writes.generation.fetch_add(1, Ordering::Relaxed);
                let result = crate::library::trash::move_article(library_dir, &id, to_trash, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::SetArticleNote { id, note, resp } => {
                let result = articles::set_article_note(library_dir, &id, note, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::SetEntryColor { id, color, resp } => {
                let r = entries::set_entry_color(library_dir, &id, color, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::BookmarkEntry {
                url,
                title,
                created_at,
                published_at,
                updated_at,
                summary,
                color,
                resp,
            } => {
                // Existing-vs-new decided INSIDE the entry lane: a concurrent create of the
                // same URL (a feed) cannot slip between the check and the write, so the
                // bookmark color is never silently dropped.
                let r = async {
                    let id = crate::util::url_hash12(&crate::util::normalize_url(&url)?);
                    let outcome = if entries::find_entry_path(library_dir, &id).await?.is_some() {
                        let color = color.or_else(|| Some("blue".into()));
                        let entry =
                            entries::set_entry_color(library_dir, &id, color, token).await?;
                        BookmarkOutcome::Updated(entry)
                    } else {
                        let article = entries::write_read_entry(
                            library_dir,
                            &url,
                            &title,
                            &created_at,
                            published_at.as_deref(),
                            updated_at.as_deref(),
                            summary.as_deref(),
                            Some(color.as_deref().unwrap_or("blue")),
                            token,
                        )
                        .await?;
                        BookmarkOutcome::Added(Box::new(article))
                    };
                    Ok::<BookmarkOutcome, EntryError>(outcome)
                }
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::SaveTopic {
                id,
                title,
                description,
                threshold,
                entities,
                resp,
            } => {
                let r = topics::save_topic(
                    library_dir,
                    &id,
                    &title,
                    &description,
                    threshold,
                    entities,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::CreateTopicWithMember {
                id,
                title,
                description,
                threshold,
                entity,
                resp,
            } => {
                let r = async {
                    let article_id = match &entity {
                        Reference::Entry { id } => id,
                        Reference::Annotation {
                            article_id: Some(article_id),
                            ..
                        } if !article_id.is_empty() => article_id,
                        Reference::Annotation { .. } | Reference::Note { .. } => {
                            return Err(WriterError::Entry(EntryError::NotFound));
                        }
                    };
                    let article = articles::read_article(library_dir, article_id).await?;
                    if let Reference::Annotation { id, .. } = &entity
                        && !article
                            .annotations
                            .iter()
                            .any(|annotation| annotation.id == *id)
                    {
                        return Err(WriterError::Entry(EntryError::NotFound));
                    }
                    topics::save_topic(
                        library_dir,
                        &id,
                        &title,
                        &description,
                        threshold,
                        vec![entity],
                        token,
                    )
                    .await
                    .map_err(WriterError::from)
                }
                .await;
                let _ = resp.send(r);
            }
            Op::EditTopicMeta {
                id,
                title,
                description,
                threshold,
                resp,
            } => {
                // Read the current items and rewrite with the edited metadata, all inside
                // the lane — no item change made concurrently can be lost.
                let r = topics::edit_topic_meta(
                    library_dir,
                    &id,
                    &title,
                    &description,
                    threshold,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::DeleteTopic { id, resp } => {
                let r = topics::delete_topic(library_dir, &id, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }

            Op::AddTopicEntity {
                topic_id,
                entity,
                resp,
            } => {
                let r = topics::add_topic_entity(library_dir, &topic_id, entity, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::ReplaceTopicEntity {
                topic_id,
                old_id,
                entity,
                resp,
            } => {
                let r =
                    topics::replace_topic_entity(library_dir, &topic_id, &old_id, entity, token)
                        .await
                        .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::RemoveTopicEntity {
                topic_id,
                entity_id,
                resp,
            } => {
                let r = topics::remove_topic_entity(library_dir, &topic_id, &entity_id, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }

            Op::UpdateFeedSettings {
                id,
                title,
                article_view,
                unread,
                resp,
            } => {
                let r = feeds::update_feed_settings(
                    library_dir,
                    &id,
                    &title,
                    article_view,
                    &unread,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::RemoveFeed { id, resp } => {
                let r = feeds::remove_feed(library_dir, &id, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::MarkFeedArticlesDeleted {
                id,
                urls,
                revision,
                resp,
            } => {
                let result = feeds::mark_articles_deleted(library_dir, &id, &urls, token)
                    .await
                    .map(|changed| {
                        if changed {
                            revision.fetch_add(1, std::sync::atomic::Ordering::Release);
                        }
                    })
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::WriteFeedEntry {
                suppression,
                revision,
                url,
                title,
                published_at,
                updated_at,
                summary,
                resp,
            } => {
                // Existence check AND write inside the entry lane, so a concurrent create
                // (another feed carrying the same entry) or a user write to the same file
                // cannot interleave. The shared Markdown upsert also preserves existing
                // data if a creation caller encounters an existing file.
                let r = async {
                    let normalized_url =
                        crate::util::normalize_url(&url).map_err(EntryError::from)?;
                    let id = crate::util::url_hash12(&normalized_url);
                    if crate::library::trash::blocks_writes(library_dir, &id).await? {
                        return Ok(None);
                    }
                    if let Some(suppression) = suppression
                        && suppression
                            .contains(library_dir, &normalized_url, &revision)
                            .await?
                    {
                        return Ok(None);
                    }
                    if let Some(path) = entries::find_entry_path(library_dir, &id).await? {
                        crate::persistence::documents::repair_identity(&path, token).await?;
                        Ok(None)
                    } else {
                        entries::write_entry(
                            library_dir,
                            &url,
                            &title,
                            published_at.as_deref(),
                            updated_at.as_deref(),
                            summary.as_deref(),
                            token,
                        )
                        .await
                        .map(Some)
                        .map_err(WriterError::from)
                    }
                }
                .await;
                let _ = resp.send(r);
            }
            Op::WriteFeedAtom {
                id,
                atom,
                require_exists,
                resp,
            } => {
                let r = feeds::write_feed_atom(library_dir, &id, &atom, require_exists, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
        }
    }
}
