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
        article_view: Option<crate::types::ArticleView>,
        resp: oneshot::Sender<
            Result<Option<crate::library::reading_history::VisitTime>, WriterError>,
        >,
    },
    RemoveHistoryArticles {
        entry_ids: Arc<HashSet<String>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    ClearReadingHistory {
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    EditHistoryNavigation {
        edit: crate::library::reading_history::navigation::NavigationEdit,
        resp: oneshot::Sender<
            Result<
                Option<crate::library::reading_history::navigation::NavigationResult>,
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
    OrganizeFavorites {
        edit: crate::favorites::FavoriteEdit,
        resp: oneshot::Sender<Result<crate::favorites::Favorites, WriterError>>,
    },
    MergeTagFavorites {
        source: String,
        destination: String,
        survivor: String,
        resp: oneshot::Sender<Result<crate::favorites::Favorites, WriterError>>,
    },
    RetireSmartFolderTag {
        losing: String,
        survivor: Option<String>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    RemoveDeletedFavorites {
        ids: Arc<HashSet<String>>,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetFavorite {
        target: crate::favorites::FavoriteTarget,
        favorited: bool,
        placement: Option<crate::favorites::FavoritePlacement>,
        resp: oneshot::Sender<Result<crate::favorites::Favorites, WriterError>>,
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
    SaveFavicon {
        id: String,
        url: String,
        data: String,
        resp: oneshot::Sender<Result<Option<Article>, WriterError>>,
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
        preserve_comment: bool,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    SetAnnotationComment {
        article_id: String,
        annotation_id: String,
        comment: Option<String>,
        resp: oneshot::Sender<Result<Article, WriterError>>,
    },
    DeleteAnnotation {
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
    ClearImportDate {
        id: String,
        resp: oneshot::Sender<Result<(), WriterError>>,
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
    MoveArticle {
        id: String,
        to_trash: bool,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    SetArticleComment {
        id: String,
        comment: Option<String>,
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
    /// entry exists, it gets the color, if any, and the tags; otherwise a read
    /// (already-read) entry is created carrying both. One write saves them and
    /// `imported_at`, so an entry whose tags cannot be saved is left as it was.
    BookmarkEntry {
        url: String,
        title: String,
        created_at: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        color: Option<String>,
        tag_ids: Vec<String>,
        imported_at: String,
        resp: oneshot::Sender<Result<BookmarkOutcome, WriterError>>,
    },
    SaveTopic {
        id: String,
        title: String,
        summary: String,
        threshold: Option<f32>,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    /// Edits a topic's metadata without touching its member references. The existing
    /// items are re-read and written back inside the topic's lane, so a
    /// concurrent item add/remove cannot be lost.
    EditTopicMeta {
        id: String,
        title: String,
        summary: String,
        threshold: Option<f32>,
        resp: oneshot::Sender<Result<Topic, WriterError>>,
    },
    DeleteTopic {
        id: String,
        resp: oneshot::Sender<Result<(), WriterError>>,
    },
    UpdateFeedSettings {
        id: String,
        title: String,
        article_view: Option<crate::types::ArticleView>,
        ids: crate::persistence::feeds::FeedStateIds,
        resp: oneshot::Sender<Result<Feed, WriterError>>,
    },
    DeleteFeed {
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
        resp: oneshot::Sender<Result<Option<Feed>, WriterError>>,
    },
    WriteFeedEntry {
        suppression: Option<Arc<FeedSuppression>>,
        revision: Arc<std::sync::atomic::AtomicU64>,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        resp: oneshot::Sender<Result<Option<Entry>, WriterError>>,
    },
    /// Write a feed's `.atom` (feed lane). Submitted by the orchestration only AFTER every
    /// `WriteFeedEntry` for the feed has completed, preserving the entries-before-atom
    /// ordering invariant across the per-entry lanes. `require_exists` gates the write on
    /// the feed still being present (a refresh must not resurrect a feed the user deleted
    /// during the network fetch); it is `false` for `add_feed`, which creates the feed. The
    /// existence check and the write are atomic on the feed lane, serialized against
    /// `delete_feed`.
    WriteFeedAtom {
        id: String,
        atom: Box<Atom>,
        require_exists: bool,
        resp: oneshot::Sender<Result<Option<feeds::SavedAtom>, WriterError>>,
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
            | Op::RemoveHistoryArticles { .. }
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
            | Op::RetireSmartFolderTag { .. }
            | Op::RemoveDeletedFavorites { .. }
            | Op::MergeTagFavorites { .. }
            | Op::SetFavorite { .. }
            | Op::OrganizeFavorites { .. } => "favorites".into(),
            Op::RecoverImages { id, .. }
            | Op::RepairSummary { id, .. }
            | Op::SaveArticle { id, .. }
            | Op::SaveFavicon { id, .. }
            | Op::AddAnnotation { article_id: id, .. }
            | Op::ReplaceAnnotation { article_id: id, .. }
            | Op::SetAnnotationComment { article_id: id, .. }
            | Op::DeleteAnnotation { article_id: id, .. }
            | Op::PatchTagLabels { id, .. }
            | Op::SetAnnotationTag { article_id: id, .. }
            | Op::SetEntryTag { id, .. }
            | Op::SetEntryUnread { id, .. }
            | Op::ClearImportDate { id, .. }
            | Op::BeginTrashDeletion { id, .. }
            | Op::FinishTrashDeletion { id, .. }
            | Op::MoveArticle { id, .. }
            | Op::SetArticleComment { id, .. }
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
            | Op::EditTopicMeta { id, .. }
            | Op::DeleteTopic { id, .. } => format!("topic/{id}"),
            Op::UpdateFeedSettings { id, .. }
            | Op::MarkFeedArticlesDeleted { id, .. }
            | Op::DeleteFeed { id, .. }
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
            Op::RemoveHistoryArticles { .. } => "remove_history_articles",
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
            Op::OrganizeFavorites { .. } => "organize_favorites",
            Op::RetireSmartFolderTag { .. } => "retire_smart_folder_tag",
            Op::RemoveDeletedFavorites { .. } => "remove_deleted_favorites",
            Op::MergeTagFavorites { .. } => "merge_tag_favorites",
            Op::SetFavorite { .. } => "set_favorite",
            Op::RecoverImages { .. } => "recover_images",
            Op::RepairSummary { .. } => "repair_summary",
            Op::EnsureHistoryPdfIdentity { .. } => "ensure_history_pdf_identity",
            Op::SavePdf { .. } => "save_pdf",
            Op::SaveArticle { .. } => "save_article",
            Op::SaveFavicon { .. } => "save_favicon",
            Op::AddAnnotation { .. } => "add_annotation",
            Op::ReplaceAnnotation { .. } => "replace_annotation",
            Op::SetAnnotationComment { .. } => "set_annotation_comment",
            Op::DeleteAnnotation { .. } => "delete_annotation",
            Op::PatchTagLabels { .. } => "patch_tag_labels",
            Op::SetEntryTag { .. } => "set_entry_tag",
            Op::SetAnnotationTag { .. } => "set_annotation_tag",
            Op::SetEntryUnread { .. } => "set_entry_unread",
            Op::ClearImportDate { .. } => "clear_import_date",
            Op::BeginTrashDeletion { .. } => "begin_trash_deletion",
            Op::FinishTrashDeletion { .. } => "finish_trash_deletion",
            Op::MoveArticle { .. } => "move_article",
            Op::SetArticleComment { .. } => "set_article_comment",
            Op::SetEntryColor { .. } => "set_entry_color",
            Op::BookmarkEntry { .. } => "bookmark_entry",
            Op::SaveTopic { .. } => "save_topic",
            Op::EditTopicMeta { .. } => "edit_topic_meta",
            Op::DeleteTopic { .. } => "delete_topic",
            Op::UpdateFeedSettings { .. } => "update_feed_settings",
            Op::DeleteFeed { .. } => "delete_feed",
            Op::MarkFeedArticlesDeleted { .. } => "mark_feed_article_deleted",
            Op::WriteFeedEntry { .. } => "write_feed_entry",
            Op::WriteFeedAtom { .. } => "write_feed_atom",
        }
    }

    /// Refuse without executing, answering the caller with `error`.
    pub(super) fn refuse(self, error: fn() -> WriterError) {
        match self {
            Op::RetireSmartFolderTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveDeletedFavorites { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveUnreferencedFavicons { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetDocumentIndexing { resp, .. } | Op::SetReadingHistory { resp, .. } => {
                drop(resp.send(Err(error())))
            }
            Op::RecordHistoryVisit { resp, .. } => drop(resp.send(Err(error()))),
            Op::RemoveHistoryArticles { resp, .. } | Op::ClearReadingHistory { resp } => {
                drop(resp.send(Err(error())))
            }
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
            Op::SetFavorite { resp, .. }
            | Op::OrganizeFavorites { resp, .. }
            | Op::MergeTagFavorites { resp, .. } => drop(resp.send(Err(error()))),
            Op::RepairSummary { resp, .. } => drop(resp.send(Err(error()))),
            Op::EnsureHistoryPdfIdentity { resp, .. } => drop(resp.send(Err(error()))),
            Op::SavePdf { resp, .. } => drop(resp.send(Err(error()))),
            Op::RecoverImages { resp, .. } | Op::SaveArticle { resp, .. } => {
                drop(resp.send(Err(error())))
            }
            Op::SaveFavicon { resp, .. } => drop(resp.send(Err(error()))),
            Op::AddAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::ReplaceAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetAnnotationComment { resp, .. } => drop(resp.send(Err(error()))),
            Op::DeleteAnnotation { resp, .. } => drop(resp.send(Err(error()))),
            Op::PatchTagLabels { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetAnnotationTag { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryUnread { resp, .. } => drop(resp.send(Err(error()))),
            Op::ClearImportDate { resp, .. } => drop(resp.send(Err(error()))),
            Op::BeginTrashDeletion { resp, .. } => drop(resp.send(Err(error()))),
            Op::FinishTrashDeletion { resp, .. } => drop(resp.send(Err(error()))),
            Op::MoveArticle { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetArticleComment { resp, .. } => drop(resp.send(Err(error()))),
            Op::SetEntryColor { resp, .. } => drop(resp.send(Err(error()))),
            Op::BookmarkEntry { resp, .. } => drop(resp.send(Err(error()))),
            Op::SaveTopic { resp, .. } => drop(resp.send(Err(error()))),
            Op::DeleteTopic { resp, .. } => drop(resp.send(Err(error()))),
            Op::EditTopicMeta { resp, .. } => drop(resp.send(Err(error()))),
            Op::UpdateFeedSettings { resp, .. } => drop(resp.send(Err(error()))),
            Op::DeleteFeed { resp, .. } => drop(resp.send(Err(error()))),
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
                article_view,
                resp,
            } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::record_visit(
                        &library_dir,
                        &entry_id,
                        visited_at,
                        article_view,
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
            Op::RemoveHistoryArticles { entry_ids, resp } => {
                let library_dir = library_dir.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    crate::library::reading_history::remove_articles(
                        &library_dir,
                        &entry_ids,
                        token,
                    )
                })
                .await
                .map_err(std::io::Error::other)
                .and_then(|result| result)
                .map_err(EntryError::from)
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
                    let article = match articles::read_article(library_dir, &id).await {
                        Err(entries::EntryError::NotFound) => {
                            articles::read_trashed_article(library_dir, &id).await?
                        }
                        result => result?,
                    };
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
            Op::OrganizeFavorites { edit, resp } => {
                let result = crate::favorites::Favorites::organize(library_dir, edit, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::MergeTagFavorites {
                source,
                destination,
                survivor,
                resp,
            } => {
                let result = crate::favorites::Favorites::merge_tag_favorites(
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
            Op::RetireSmartFolderTag {
                losing,
                survivor,
                resp,
            } => {
                let result = crate::smart_folders::retire_tag(
                    library_dir,
                    &losing,
                    survivor.as_deref(),
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::RemoveDeletedFavorites { ids, resp } => {
                let result =
                    crate::favorites::Favorites::remove_deleted_entries(library_dir, &ids, token)
                        .await;
                let _ = resp.send(result.map_err(WriterError::from));
            }
            Op::SetFavorite {
                target,
                favorited,
                placement,
                resp,
            } => {
                let result = crate::favorites::Favorites::set(
                    library_dir,
                    target,
                    favorited,
                    placement,
                    token,
                )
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
                    Ok(mut article) => {
                        crate::persistence::pdfs::remove_after_html(library_dir, &url, token)
                            .await
                            .map(|_| {
                                article.meta.resource_reference =
                                    crate::domain::ResourceReference::None;
                                article
                            })
                            .map_err(WriterError::from)
                    }
                    Err(error) => Err(error),
                };
                drop(saving);
                let _ = resp.send(r);
            }
            Op::SaveFavicon {
                id,
                url,
                data,
                resp,
            } => {
                let saving = favicon_writes.saves.read().await;
                favicon_writes.generation.fetch_add(1, Ordering::Relaxed);
                let r = articles::save_favicon(library_dir, &id, &url, data, token)
                    .await
                    .map_err(WriterError::from);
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
                preserve_comment,
                resp,
            } => {
                let r = articles::replace_annotation(
                    library_dir,
                    &article_id,
                    &old_id,
                    annotation,
                    preserve_comment,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::SetAnnotationComment {
                article_id,
                annotation_id,
                comment,
                resp,
            } => {
                let result = articles::set_annotation_comment(
                    library_dir,
                    &article_id,
                    &annotation_id,
                    comment,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::DeleteAnnotation {
                article_id,
                annotation_id,
                resp,
            } => {
                let r =
                    articles::delete_annotation(library_dir, &article_id, &annotation_id, token)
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
            Op::ClearImportDate { id, resp } => {
                let result = entries::clear_import_date(library_dir, &id, token)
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
            Op::MoveArticle { id, to_trash, resp } => {
                let _reference_change = favicon_writes.saves.read().await;
                favicon_writes.generation.fetch_add(1, Ordering::Relaxed);
                let result = crate::library::trash::move_article(library_dir, &id, to_trash, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(result);
            }
            Op::SetArticleComment { id, comment, resp } => {
                let result = articles::set_article_comment(library_dir, &id, comment, token)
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
                tag_ids,
                imported_at,
                resp,
            } => {
                // Existing-vs-new decided INSIDE the entry lane: a concurrent create of the
                // same URL (a feed) cannot slip between the check and the write, so the
                // bookmark color is never silently dropped.
                let r = async {
                    let id = crate::util::url_hash12(
                        &crate::util::normalize_url(&url).map_err(EntryError::from)?,
                    );
                    let outcome = if entries::find_entry_path(library_dir, &id).await?.is_some() {
                        let (entry, changes) = entries::add_bookmark(
                            library_dir,
                            &id,
                            color,
                            &tag_ids,
                            &imported_at,
                            token,
                        )
                        .await?;
                        BookmarkOutcome::Updated(Box::new(entry), changes)
                    } else {
                        let tags = entries::assignment_names(library_dir, &tag_ids).await?;
                        let article = entries::write_read_entry(
                            library_dir,
                            &url,
                            &title,
                            &created_at,
                            published_at.as_deref(),
                            updated_at.as_deref(),
                            summary.as_deref(),
                            &tags,
                            color.as_deref(),
                            &imported_at,
                            token,
                        )
                        .await?;
                        BookmarkOutcome::Added(Box::new(article))
                    };
                    Ok::<BookmarkOutcome, WriterError>(outcome)
                }
                .await;
                let _ = resp.send(r);
            }
            Op::SaveTopic {
                id,
                title,
                summary,
                threshold,
                resp,
            } => {
                let r = topics::save_topic(library_dir, &id, &title, &summary, threshold, token)
                    .await
                    .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::EditTopicMeta {
                id,
                title,
                summary,
                threshold,
                resp,
            } => {
                // Read the current items and rewrite with the edited metadata, all inside
                // the lane — no item change made concurrently can be lost.
                let r =
                    topics::edit_topic_meta(library_dir, &id, &title, &summary, threshold, token)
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

            Op::UpdateFeedSettings {
                id,
                title,
                article_view,
                ids,
                resp,
            } => {
                let r = feeds::update_feed_settings(
                    library_dir,
                    &id,
                    &title,
                    article_view,
                    &ids,
                    token,
                )
                .await
                .map_err(WriterError::from);
                let _ = resp.send(r);
            }
            Op::DeleteFeed { id, resp } => {
                let r = feeds::delete_feed(library_dir, &id, token)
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
                    .inspect(|changed| {
                        if changed.is_some() {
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
