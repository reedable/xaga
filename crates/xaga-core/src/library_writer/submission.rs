use super::*;

impl LibraryWriter {
    pub async fn set_document_indexing(
        &self,
        version: crate::library::LibraryVersion,
        enabled: bool,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::SetDocumentIndexing {
                version,
                enabled,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn set_reading_history(
        &self,
        version: crate::library::LibraryVersion,
        enabled: bool,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::SetReadingHistory {
                version,
                enabled,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn record_history_visit(
        &self,
        entry_id: String,
        visited_at: Option<chrono::DateTime<chrono::Utc>>,
        article_view: Option<crate::types::ArticleView>,
    ) -> Result<Option<crate::library::reading_history::VisitTime>, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RecordHistoryVisit {
                entry_id,
                visited_at: visited_at.unwrap_or_else(chrono::Utc::now),
                article_view,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn clear_reading_history(&self) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::ClearReadingHistory { resp }, rx)
            .await
    }

    pub async fn edit_history_navigation(
        &self,
        edit: crate::library::reading_history::navigation::NavigationEdit,
    ) -> Result<Option<crate::library::reading_history::navigation::NavigationResult>, WriterError>
    {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::EditHistoryNavigation { edit, resp },
            rx,
        )
        .await
    }

    pub(crate) async fn repair_identity(
        &self,
        path: PathBuf,
        kind: crate::persistence::identity::Record,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RepairIdentity { path, kind, resp },
            rx,
        )
        .await
    }

    pub async fn ensure_history_pdf_identity(
        &self,
        url: String,
    ) -> Result<Option<String>, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::EnsureHistoryPdfIdentity { url, resp },
            rx,
        )
        .await
    }

    pub async fn save_pdf(&self, url: String, bytes: Option<Vec<u8>>) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::SavePdf { url, bytes, resp }, rx)
            .await
    }
    pub(super) async fn submit<T>(
        &self,
        tier: Tier,
        op: Op,
        rx: oneshot::Receiver<Result<T, WriterError>>,
    ) -> Result<T, WriterError> {
        // Fast-fail once shutdown has begun, so a late submit is refused synchronously
        // instead of landing in the channel buffer the dispatcher will no longer drain
        // (a buffered Op holds its responder alive → the caller would await forever).
        if self.shutting_down.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(self.refusal());
        }
        self.tx
            .send(Msg::Submit(tier, Box::new(op)))
            .map_err(|_| WriterError::Closed)?;
        // An operation interrupted by ownership loss fails at whichever commit it
        // reached; report the cause rather than that step's error.
        rx.await
            .map_err(|_| WriterError::Closed)?
            .map_err(|error| match self.refusal() {
                lost @ WriterError::OwnershipLost => {
                    log::warn!("write interrupted by ownership loss: {error}");
                    lost
                }
                _ => error,
            })
    }

    // ── Write API (mirrors the persistence write API, minus library_dir) ─────────────

    pub(crate) async fn repair_summary(
        &self,
        id: String,
        summary: String,
    ) -> Result<bool, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RepairSummary { id, summary, resp },
            rx,
        )
        .await
    }

    pub(crate) async fn remove_unreferenced_favicons(
        &self,
        generation: u64,
        referenced: HashSet<String>,
        candidates: Option<HashSet<String>>,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            if candidates.is_some() {
                Tier::Interactive
            } else {
                Tier::Regular
            },
            Op::RemoveUnreferencedFavicons {
                generation,
                referenced,
                candidates,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn recover_images(
        &self,
        id: String,
        recovery: crate::persistence::image_recovery::ImageRecovery,
        data: std::collections::HashMap<String, String>,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RecoverImages {
                id,
                recovery,
                data,
                resp,
            },
            rx,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn save_article(
        &self,
        tier: Tier,
        id: String,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        favicon: Option<String>,
        markdown: String,
        url_data: std::collections::HashMap<String, String>,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::SaveArticle {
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
        };
        self.submit(tier, op, rx).await
    }

    /// `create_article` = `save_article` with the id derived from the URL hash, exactly
    /// as the persistence layer derives it — the id must be known here to key the lane.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_article(
        &self,
        tier: Tier,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        favicon: Option<String>,
        markdown: String,
        url_data: std::collections::HashMap<String, String>,
    ) -> Result<Article, WriterError> {
        let normalized = crate::util::normalize_url(&url)
            .map_err(|e| WriterError::Entry(EntryError::from(e)))?;
        let id = crate::util::url_hash12(&normalized);
        self.save_article(
            tier,
            id,
            url,
            title,
            published_at,
            updated_at,
            summary,
            favicon,
            markdown,
            url_data,
        )
        .await
    }

    /// Saves a favicon that arrived after its article. Returns the article if its
    /// favicon changed.
    pub async fn save_favicon(
        &self,
        id: String,
        url: String,
        data: String,
    ) -> Result<Option<Article>, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::SaveFavicon {
            id,
            url,
            data,
            resp,
        };
        self.submit(Tier::Regular, op, rx).await
    }

    pub async fn add_annotation(
        &self,
        tier: Tier,
        article_id: String,
        annotation: Annotation,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::AddAnnotation {
            article_id,
            annotation,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    /// When preserving the comment, read it from the live annotation in the writer lane.
    pub async fn replace_annotation_with_comment_policy(
        &self,
        tier: Tier,
        article_id: String,
        old_id: String,
        annotation: Annotation,
        preserve_comment: bool,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::ReplaceAnnotation {
            article_id,
            old_id,
            annotation,
            preserve_comment,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    pub async fn set_annotation_comment(
        &self,
        tier: Tier,
        article_id: String,
        annotation_id: String,
        comment: Option<String>,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            tier,
            Op::SetAnnotationComment {
                article_id,
                annotation_id,
                comment,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn delete_annotation(
        &self,
        tier: Tier,
        article_id: String,
        annotation_id: String,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::DeleteAnnotation {
            article_id,
            annotation_id,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    pub async fn set_annotation_tag(
        &self,
        article_id: String,
        annotation_id: String,
        tag_id: String,
        assigned: bool,
    ) -> Result<crate::tags::AnnotationTagChange, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::SetAnnotationTag {
                article_id,
                annotation_id,
                tag_id,
                assigned,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn set_entry_tag(
        &self,
        id: String,
        tag_id: String,
        assigned: bool,
    ) -> Result<crate::tags::EntryTagChange, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::SetEntryTag {
                id,
                tag_id,
                assigned,
                resp,
            },
            rx,
        )
        .await
    }

    /// Sets reading state without changing organizational tags.
    pub async fn set_entry_unread(
        &self,
        tier: Tier,
        id: String,
        is_unread: bool,
    ) -> Result<Entry, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            tier,
            Op::SetEntryUnread {
                id,
                is_unread,
                resp,
            },
            rx,
        )
        .await
    }

    /// Removes an Entry's import date, so Imported no longer lists it.
    pub async fn clear_import_date(&self, tier: Tier, id: String) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(tier, Op::ClearImportDate { id, resp }, rx)
            .await
    }

    /// Move the saved Article and its PDF representation between the library and Trash.
    pub async fn move_article(&self, id: String, to_trash: bool) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::MoveArticle { id, to_trash, resp },
            rx,
        )
        .await
    }

    /// Set or clear an article comment without changing its bookmark color.
    pub async fn set_article_comment(
        &self,
        tier: Tier,
        id: String,
        comment: Option<String>,
    ) -> Result<Article, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(tier, Op::SetArticleComment { id, comment, resp }, rx)
            .await
    }

    pub async fn set_entry_color(
        &self,
        tier: Tier,
        id: String,
        color: Option<String>,
    ) -> Result<Entry, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::SetEntryColor { id, color, resp };
        self.submit(tier, op, rx).await
    }

    /// Bookmark an entry (bookmark-import path): ensure it exists as a read entry and
    /// carries the bookmark's color, if any, and its tags, deciding existing-vs-new inside
    /// the entry lane so a concurrent create cannot cause the marking to be dropped.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn bookmark_entry(
        &self,
        tier: Tier,
        url: String,
        title: String,
        created_at: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
        color: Option<String>,
        tag_ids: Vec<String>,
        imported_at: String,
    ) -> Result<BookmarkOutcome, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::BookmarkEntry {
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
        };
        self.submit(tier, op, rx).await
    }

    pub(crate) async fn save_topic(
        &self,
        tier: Tier,
        id: String,
        title: String,
        summary: String,
        threshold: Option<f32>,
    ) -> Result<Topic, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::SaveTopic {
            id,
            title,
            summary,
            threshold,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    /// Edit a topic's metadata, preserving its current items (read + write inside the
    /// lane). Use this for UI topic edits; use `save_topic` only when setting an explicit
    /// member references.
    pub async fn edit_topic_meta(
        &self,
        tier: Tier,
        id: String,
        title: String,
        summary: String,
        threshold: Option<f32>,
    ) -> Result<Topic, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::EditTopicMeta {
            id,
            title,
            summary,
            threshold,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    /// `create_topic` = `save_topic` under a fresh UUID, minted here to key the lane.
    pub async fn create_topic(
        &self,
        tier: Tier,
        title: String,
        summary: String,
        threshold: Option<f32>,
    ) -> Result<Topic, WriterError> {
        let id = uuid::Uuid::new_v4().to_string();
        self.save_topic(tier, id, title, summary, threshold).await
    }

    pub async fn delete_topic(&self, tier: Tier, id: String) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::DeleteTopic { id, resp };
        self.submit(tier, op, rx).await
    }

    pub(crate) async fn mutate_tags(
        &self,
        mutation: crate::tags::Mutation,
    ) -> Result<crate::tags::Tags, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::MutateTags {
                mutation,
                resp,
                updates: self.tag_updates.clone(),
                generations: self.rename_generations.clone(),
            },
            rx,
        )
        .await
    }

    pub(crate) async fn wait_for_indexed_renames(&self) -> Result<(), WriterError> {
        self.resume_tag_renames().await?;
        loop {
            if self.is_shutting_down() {
                return Err(self.refusal());
            }
            if self
                .rename_tasks
                .lock()
                .unwrap()
                .values()
                .all(|task| task.is_finished())
            {
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    pub fn subscribe_to_tag_updates(
        &self,
    ) -> flume::Receiver<Result<crate::tags::TagSnapshot, WriterError>> {
        self.tag_updates_rx.clone()
    }

    pub(crate) fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Commit the reservation; the command then enqueues typed indexed cleanup.
    pub async fn delete_tag(&self, id: String) -> Result<crate::tags::TagSnapshot, WriterError> {
        Ok(self
            .mutate_tags(crate::tags::Mutation::Delete { id })
            .await?
            .snapshot())
    }

    pub(crate) fn report_tag_error(&self, error: WriterError) {
        let _ = self.tag_updates.send(Err(error));
    }

    pub async fn rename_tag(
        &self,
        id: String,
        name: String,
    ) -> Result<crate::tags::TagSnapshot, WriterError> {
        let store = self
            .mutate_tags(crate::tags::Mutation::Rename { id, name })
            .await?;
        self.resume_tag_renames().await?;
        Ok(store.snapshot())
    }

    pub async fn resume_tag_renames(&self) -> Result<(), WriterError> {
        crate::tags::rename::resume(self).await
    }

    /// Applies unfinished Tag changes to every Entry file. Required before the index
    /// is deleted, because those changes otherwise find their files through it.
    pub async fn patch_unfinished_tags(&self) -> Result<(), WriterError> {
        crate::tags::conversion::patch_files(self).await
    }

    pub(crate) async fn patch_tag_name(
        &self,
        id: String,
        old_name: String,
        new_name: Option<String>,
    ) -> Result<(), WriterError> {
        self.patch_tag_labels(id, vec![old_name], new_name).await
    }

    pub(crate) async fn patch_tag_labels(
        &self,
        id: String,
        old_names: Vec<String>,
        new_name: Option<String>,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::PatchTagLabels {
                id,
                old_names,
                new_name,
                resp,
            },
            rx,
        )
        .await
    }

    /// Resolve current source assignments in the registry lane before enqueuing an index job.
    pub(crate) async fn resolve_annotation_tags(
        &self,
        id: String,
    ) -> Result<(crate::tags::Tags, crate::tags::AnnotationTagIds), WriterError> {
        let (store, _, ids) = self.resolve_annotation_snapshot(id).await?;
        Ok((store, ids))
    }

    pub(crate) async fn resolve_annotation_snapshot(
        &self,
        id: String,
    ) -> Result<
        (
            crate::tags::Tags,
            Vec<Annotation>,
            crate::tags::AnnotationTagIds,
        ),
        WriterError,
    > {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::ResolveAnnotationTags { id, resp },
            rx,
        )
        .await
    }

    pub(crate) async fn resolve_entry_tags(
        &self,
        id: String,
    ) -> Result<(crate::tags::Tags, Vec<String>), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::ResolveEntityTags { id, resp }, rx)
            .await
    }

    pub async fn create_tag(&self, name: String) -> Result<crate::tags::TagCreation, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::CreateTag { name, resp }, rx)
            .await
    }

    #[cfg(test)]
    pub(crate) async fn discover_tags(
        &self,
        names: Vec<String>,
    ) -> Result<crate::tags::Tags, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::DiscoverTags { names, resp }, rx)
            .await
    }

    pub async fn edit_smart_folder(
        &self,
        edit: crate::smart_folders::SmartFolderEdit,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::EditSmartFolder { edit, resp }, rx)
            .await
    }

    /// Finish a Smart Folder creation or removal left by an interrupted run.
    pub async fn resume_smart_folders(&self) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::ResumeSmartFolders { resp }, rx)
            .await
    }

    pub async fn organize_favorites(
        &self,
        edit: crate::favorites::FavoriteEdit,
    ) -> Result<crate::favorites::Favorites, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(Tier::Interactive, Op::OrganizeFavorites { edit, resp }, rx)
            .await
    }

    /// Replace favorites on merged tags with one on the survivor; repeatable.
    pub(crate) async fn merge_tag_favorites(
        &self,
        source: String,
        destination: String,
        survivor: String,
    ) -> Result<crate::favorites::Favorites, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::MergeTagFavorites {
                source,
                destination,
                survivor,
                resp,
            },
            rx,
        )
        .await
    }

    /// Remove or replace a retiring Tag in every Smart Folder's criteria.
    pub(crate) async fn retire_smart_folder_tag(
        &self,
        losing: String,
        survivor: Option<String>,
    ) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RetireSmartFolderTag {
                losing,
                survivor,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn set_favorite(
        &self,
        target: crate::favorites::FavoriteTarget,
        favorited: bool,
    ) -> Result<crate::favorites::Favorites, WriterError> {
        self.set_favorite_with_placement(target, favorited, None)
            .await
    }

    pub async fn set_favorite_with_placement(
        &self,
        target: crate::favorites::FavoriteTarget,
        favorited: bool,
        placement: Option<crate::favorites::FavoritePlacement>,
    ) -> Result<crate::favorites::Favorites, WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::SetFavorite {
                target,
                favorited,
                placement,
                resp,
            },
            rx,
        )
        .await
    }

    pub async fn update_feed_settings(
        &self,
        tier: Tier,
        id: String,
        title: String,
        article_view: Option<crate::types::ArticleView>,
        ids: crate::persistence::feeds::FeedStateIds,
    ) -> Result<Feed, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::UpdateFeedSettings {
            id,
            title,
            article_view,
            ids,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    pub async fn delete_feed(&self, tier: Tier, id: String) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::DeleteFeed { id, resp };
        self.submit(tier, op, rx).await
    }

    /// Create-if-absent one feed entry, on that entry's lane. `Some` = created; `None` =
    /// already existed. `pub(crate)`: the in-core feed orchestration calls this per new
    /// entry, then calls [`write_feed_atom`](Self::write_feed_atom) once the entries land.
    pub(crate) async fn write_feed_entry(
        &self,
        tier: Tier,
        suppression: Option<Arc<FeedSuppression>>,
        url: String,
        title: String,
        published_at: Option<String>,
        updated_at: Option<String>,
        summary: Option<String>,
    ) -> Result<Option<Entry>, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::WriteFeedEntry {
            suppression,
            revision: self.feed_suppression_revision.clone(),
            url,
            title,
            published_at,
            updated_at,
            summary,
            resp,
        };
        self.submit(tier, op, rx).await
    }

    /// Write a feed's `.atom` on the feed lane. `pub(crate)`: the orchestration calls this
    /// only AFTER every `write_feed_entry` for the feed has completed (entries-before-atom).
    /// `require_exists` = update-only (a refresh): skip if the feed was removed concurrently.
    /// `Atom` is a crate-internal type, so this is unreachable from the command layer.
    pub(crate) async fn write_feed_atom(
        &self,
        tier: Tier,
        id: String,
        atom: Atom,
        require_exists: bool,
    ) -> Result<Option<crate::persistence::feeds::SavedAtom>, WriterError> {
        let (resp, rx) = oneshot::channel();
        let op = Op::WriteFeedAtom {
            id,
            atom: Box::new(atom),
            require_exists,
            resp,
        };
        self.submit(tier, op, rx).await
    }
}
