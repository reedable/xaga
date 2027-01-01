use super::*;
use std::{collections::HashSet, io, path::Path};

/// What emptying Trash changed.
#[derive(Debug, Default)]
pub struct EmptiedTrash {
    /// The IDs of the deleted articles.
    pub articles: Vec<String>,
    /// The Feeds that listed any of them, as saved without them.
    pub feeds: Vec<crate::types::Feed>,
}

impl LibraryWriter {
    /// Complete previously confirmed deletions before starting ordinary browsing.
    pub async fn resume_trash_deletions(&self) -> Result<(), WriterError> {
        let _guard = self.trash_deletion.lock().await;
        let pending = crate::library::trash::pending_deletions(self.library_dir())
            .map_err(EntryError::from)?;
        self.delete_trash_items(pending).await.map(|_| ())
    }

    /// Permanently delete the Trash items included in the user's confirmation.
    pub async fn empty_trash(
        &self,
        confirmed_ids: Vec<String>,
    ) -> Result<EmptiedTrash, WriterError> {
        let _guard = self.trash_deletion.lock().await;
        let pending = crate::library::trash::pending_deletions(self.library_dir())
            .map_err(EntryError::from)?;
        let eligible: HashSet<_> = confirmed_ids.into_iter().chain(pending).collect();
        self.delete_trash_items(eligible.into_iter().collect())
            .await
    }

    async fn delete_trash_items(&self, ids: Vec<String>) -> Result<EmptiedTrash, WriterError> {
        if ids.is_empty() {
            return Ok(EmptiedTrash::default());
        }
        // History goes first, before any deletion is pending. Losing it leaves nothing
        // inconsistent, and a failure here leaves every article in Trash.
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RemoveHistoryArticles {
                entry_ids: Arc::new(ids.iter().cloned().collect()),
                resp,
            },
            rx,
        )
        .await?;
        let mut articles = HashSet::new();
        let mut urls = HashSet::new();
        let mut favicon_candidates = HashSet::new();
        for id in ids {
            let (resp, rx) = oneshot::channel();
            let result = self
                .submit(
                    Tier::Interactive,
                    Op::BeginTrashDeletion {
                        id: id.clone(),
                        resp,
                    },
                    rx,
                )
                .await;
            let plan = match result {
                Ok(plan) => plan,
                Err(WriterError::Entry(EntryError::NotFound)) => continue,
                Err(error) => return Err(error),
            };
            urls.extend(plan.normalized_url);
            favicon_candidates.extend(plan.favicon.map(|hash| hash.to_ascii_lowercase()));
            articles.insert(id);
        }
        if articles.is_empty() {
            return Ok(EmptiedTrash::default());
        }
        let mut feeds = Vec::new();

        let library = self.library_dir();
        let urls = Arc::new(urls);
        if !urls.is_empty() {
            for id in record_ids(&crate::library::feeds_dir(library), "atom").await? {
                let (resp, rx) = oneshot::channel();
                let changed = self
                    .submit(
                        Tier::Interactive,
                        Op::MarkFeedArticlesDeleted {
                            id,
                            urls: urls.clone(),
                            revision: self.feed_suppression_revision.clone(),
                            resp,
                        },
                        rx,
                    )
                    .await?;
                feeds.extend(changed);
            }
        }
        let articles = Arc::new(articles);
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::RemoveDeletedFavorites {
                ids: articles.clone(),
                resp,
            },
            rx,
        )
        .await?;
        for id in articles.iter() {
            self.finish_trash_deletion(id.clone(), false).await?;
        }
        if !favicon_candidates.is_empty()
            && let Some(generation) = self.favicon_scan_generation()
        {
            let mut referenced = HashSet::new();
            match crate::library::trash::collect_favicon_references(library, true, &mut referenced)
                .await
            {
                Ok(()) => {
                    self.remove_unreferenced_favicons(
                        generation,
                        referenced,
                        Some(favicon_candidates),
                    )
                    .await?
                }
                Err(error) => log::warn!(
                    "retaining candidate favicons after an incomplete reference scan: {error}"
                ),
            }
        }
        for id in articles.iter() {
            self.finish_trash_deletion(id.clone(), true).await?;
        }
        Ok(EmptiedTrash {
            articles: articles.iter().cloned().collect(),
            feeds,
        })
    }

    async fn finish_trash_deletion(&self, id: String, retire: bool) -> Result<(), WriterError> {
        let (resp, rx) = oneshot::channel();
        self.submit(
            Tier::Interactive,
            Op::FinishTrashDeletion { id, retire, resp },
            rx,
        )
        .await
    }
}

async fn record_ids(dir: &Path, extension: &str) -> Result<Vec<String>, EntryError> {
    match crate::fs::symlink_metadata_async(dir).await {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(
                io::Error::new(io::ErrorKind::InvalidData, dir.display().to_string()).into(),
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut records = crate::fs::read_dir_async(dir).await?;
    let mut ids = Vec::new();
    while let Some(record) = records.next_entry().await? {
        let path = record.path();
        if path.extension().is_some_and(|value| value == extension) {
            let file_type = record.file_type().await?;
            if !file_type.is_file() {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidData, path.display().to_string()).into(),
                );
            }
            ids.push(crate::util::entity_id(&path));
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn empty_trash_suppresses_only_matching_saved_feed_entries() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        let url = "https://example.org/article";
        let id = crate::util::url_hash12(url);
        let feed_path = crate::library::feed_path(library, "same");
        std::fs::create_dir_all(feed_path.parent().unwrap()).unwrap();
        std::fs::write(
            &feed_path,
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>same</id><title>Same</title>
              <updated>2026-01-01T00:00:00Z</updated>
              <entry><id>old-id</id><title>Article</title><link href="https://example.org/article"/>
                <updated>2026-01-01T00:00:00Z</updated></entry>
            </feed>"#,
        )
        .unwrap();

        let feed = Arc::new(FeedSuppression::new("same".into()));
        let discover = |snapshot| {
            writer.write_feed_entry(
                Tier::Regular,
                Some(snapshot),
                url.into(),
                "Article".into(),
                None,
                None,
                None,
            )
        };
        assert!(discover(feed.clone()).await.unwrap().is_some());
        let target = crate::favorites::FavoriteTarget::Entry { id: id.clone() };
        writer.set_favorite(target.clone(), true).await.unwrap();
        writer.move_article(id.clone(), true).await.unwrap();
        let favorites = crate::favorites::Favorites::read(library).await.unwrap();
        assert!(favorites.contains(&target));
        assert!(
            !crate::favorites::Favorites::read_visible(library)
                .await
                .unwrap()
                .contains(&target)
        );
        assert!(discover(feed.clone()).await.unwrap().is_none());
        assert_eq!(
            crate::persistence::entries::list_trashed_entries(library)
                .await
                .unwrap()[0]
                .id,
            id
        );
        let emptied = writer.empty_trash(vec![id.clone()]).await.unwrap();
        let [changed] = &emptied.feeds[..] else {
            panic!("one Feed listed the article")
        };
        assert_eq!((changed.id.as_str(), changed.entry_count), ("same", 0));
        let ids = crate::persistence::feeds::FeedStateIds::default();
        let listed = crate::persistence::feeds::list_feeds(library, &ids)
            .await
            .unwrap();
        assert_eq!(changed.file, listed[0].file);
        assert!(
            !crate::favorites::Favorites::read(library)
                .await
                .unwrap()
                .contains(&target)
        );
        assert!(
            crate::library::trash::pending_deletions(library)
                .unwrap()
                .is_empty()
        );
        assert!(discover(feed).await.unwrap().is_none());
        assert!(
            discover(Arc::new(FeedSuppression::new("other".into())))
                .await
                .unwrap()
                .is_some()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_article_saved_with_an_address_that_is_not_a_web_page_can_be_deleted() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        let url = "file:///private/notes.html";
        let id = crate::util::url_hash12(&crate::util::normalize_url(url).unwrap());
        let path = crate::library::entry_path(library, &id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!("---\nid: {id:?}\nsource: {url}\ntitle: Saved\n---\n\nBody\n"),
        )
        .unwrap();

        let found = crate::persistence::articles::find_saved_article(library, url, Some(&writer))
            .await
            .unwrap();
        assert_eq!(found.unwrap().meta.title, "Saved");
        writer.move_article(id.clone(), true).await.unwrap();
        assert!(!path.exists());
        let emptied = writer.empty_trash(vec![id.clone()]).await.unwrap();
        assert_eq!(emptied.articles, [id]);
        assert!(
            crate::persistence::entries::list_trashed_entries(library)
                .await
                .unwrap()
                .is_empty()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn empty_trash_only_reclaims_unused_candidate_favicons_and_article_images() {
        use crate::library;
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let lock = library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        let hash = "0123456789ab";
        let unrelated = "0123456789aa";
        let shared = library::favicon_ref(hash);
        let article = |id: &str, favicon: &str| {
            let entry = library::entry_path(library, id);
            std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
            std::fs::write(
                entry,
                format!("---\nid: {id}\nsource: https://example.org/{id}\ntitle: Article\nfavicon: {favicon}\n---\n\nContent\n"),
            ).unwrap();
            let images = library::entry_images_dir(library, id);
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("asset.png"), b"local image").unwrap();
        };
        std::fs::create_dir_all(library::favicons_dir(library)).unwrap();
        std::fs::write(library::favicon_path(library, hash), b"shared favicon").unwrap();
        std::fs::write(
            library::favicon_path(library, unrelated),
            b"unrelated favicon",
        )
        .unwrap();
        article("first", &shared);
        article("second", &shared);
        writer.move_article("first".into(), true).await.unwrap();
        writer.move_article("second".into(), true).await.unwrap();
        let emptied = writer.empty_trash(vec!["first".into()]).await.unwrap();
        assert_eq!(emptied.articles, ["first"]);
        assert!(library::favicon_path(library, hash).is_file());
        assert!(!library::entry_images_dir(library, "first").exists());
        assert!(library::entry_images_dir(library, "second").is_dir());
        writer.empty_trash(vec!["second".into()]).await.unwrap();
        assert!(!library::favicon_path(library, hash).exists());
        assert!(library::favicon_path(library, unrelated).is_file());
        assert!(!library::entry_images_dir(library, "second").exists());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn emptying_trash_can_be_tried_again_after_any_step_fails() {
        use crate::library::{self, reading_history};
        const ID: &str = "0123456789ab";
        let version = library::LibraryVersion::new(0, 32);
        // A folder in the place of a file that a step reads or writes, in step order.
        let blockers = [
            ("metadata/reading-history/visits.log", true),
            ("metadata/reading-history/navigation/9.route", false),
            ("journal", false),
            ("metadata/feeds/blocked.atom", false),
            ("metadata/favorites.yaml", false),
            ("trash/pdfs/0123456789ab.pdf", false),
        ];
        for (blocker, keeps_history) in blockers {
            let directory = tempfile::tempdir().unwrap();
            let library = directory.path();
            let lock = library::open(&LibraryLocation::local(library), version)
                .unwrap()
                .unwrap();
            let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
            writer.set_reading_history(version, true).await.unwrap();
            let entry = library::entry_path(library, ID);
            std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
            std::fs::write(
                entry,
                format!("---\nsource: https://example.org/{ID}\ntitle: Article\n---\n\nBody\n"),
            )
            .unwrap();
            writer
                .record_history_visit(ID.into(), None, None)
                .await
                .unwrap();
            writer.move_article(ID.into(), true).await.unwrap();

            let path = if blocker == "journal" {
                library::trash::deletion_journal(library, ID)
            } else {
                library.join(blocker)
            };
            let saved = path.with_extension("saved");
            let had_file = path.exists();
            if had_file {
                std::fs::rename(&path, &saved).unwrap();
            }
            std::fs::create_dir_all(&path).unwrap();
            assert!(
                writer.empty_trash(vec![ID.into()]).await.is_err(),
                "{blocker}"
            );
            std::fs::remove_dir(&path).unwrap();
            if had_file {
                std::fs::rename(&saved, &path).unwrap();
            }

            // The article stays in Trash, and only a failure to remove history keeps it.
            assert!(library::entry_path(&library::trash_dir(library), ID).is_file());
            assert_eq!(
                reading_history::has_saved_history(library).unwrap(),
                keeps_history,
                "{blocker}"
            );
            let removed = writer.empty_trash(vec![ID.into()]).await.unwrap();
            assert_eq!(removed.articles, [ID], "{blocker}");
            assert!(!library::entry_path(&library::trash_dir(library), ID).exists());
            assert!(!reading_history::has_saved_history(library).unwrap());
            writer.shutdown().await;
        }
    }
}
