use tauri::State;
use xaga_core::embeddings::{Message, Payload, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::persistence::feeds;
use xaga_core::types::{ArticleView, Entry, Feed};

use super::parse_entity_filter;
use crate::error::AppError;
use crate::{AppState, get_bookmarked_ids, get_feed_state_ids};

#[tauri::command]
pub async fn list_feeds(state: State<'_, AppState>) -> Result<Vec<Feed>, AppError> {
    let _indexing = state.indexing_reads.read().await;
    let library = state.library_path();
    let ids = get_feed_state_ids(&state).await?;
    feeds::list_feeds_with_writer(&library, &ids, state.writer().as_ref())
        .await
        .map_err(AppError::from)
}

#[derive(serde::Serialize)]
pub struct AddFeedError {
    #[serde(flatten)]
    error: crate::error::SerializedError,
    #[serde(rename = "savedFeedId", skip_serializing_if = "Option::is_none")]
    saved_feed_id: Option<String>,
}

impl From<AppError> for AddFeedError {
    fn from(error: AppError) -> Self {
        Self {
            error: error.serialized(),
            saved_feed_id: None,
        }
    }
}

/// What Add Feed returns: the feed and, for a new or retried saved feed, its articles
/// built from the saved `.atom`, so the list can show them before they are indexed.
#[derive(serde::Serialize)]
pub struct AddedFeed {
    feed: Feed,
    #[serde(skip_serializing_if = "Option::is_none")]
    entries: Option<Vec<Entry>>,
}

#[tauri::command]
pub async fn add_feed(
    url: String,
    saved_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<AddedFeed, AddFeedError> {
    // Re-adding a feed that is already saved refreshes it, and its list is read from
    // the index as before. Only a new feed, or the retry of a saved feed whose first
    // refresh failed, returns its articles.
    let returns_entries = state.document_indexing()
        && match &saved_id {
            Some(_) => true,
            None => !feeds::is_saved_feed(&state.library_path(), &url).map_err(AppError::from)?,
        };
    let fetch = super::feed_ingest::FeedFetch::new(&state).await?;
    let feed = super::feed_ingest::add_feed_and_index(
        &state,
        &fetch,
        &url,
        saved_id.as_deref(),
        Tier::Interactive,
    )
    .await
    .map_err(|error| {
        let saved_feed_id = match &error {
            feeds::FeedError::SavedRefresh { id, .. } => Some(id.clone()),
            _ => saved_id,
        };
        AddFeedError {
            error: AppError::from(error).serialized(),
            saved_feed_id,
        }
    })?;
    let entries = if returns_entries {
        feeds::list_atom_entries(&state.library_path(), &feed.id, state.writer().as_ref())
            .await
            .map_err(|error| log::warn!("list the new feed's articles from its Atom: {error}"))
            .ok()
            .map(|mut entries| {
                xaga_core::query::filter::sort_entities(&mut entries);
                entries
            })
    } else {
        None
    };
    Ok(AddedFeed { feed, entries })
}

#[derive(Debug, serde::Serialize)]
pub struct FeedRefreshFailure {
    pub id: String,
    pub title: String,
    pub code: String,
    pub message: String,
}
#[derive(Debug, Default, serde::Serialize)]
pub struct FeedRefreshOutcome {
    pub feeds: Vec<Feed>,
    pub failures: Vec<FeedRefreshFailure>,
}
fn feed_refresh_failure(id: String, title: String, error: &feeds::FeedError) -> FeedRefreshFailure {
    FeedRefreshFailure {
        id,
        title,
        code: error.code().to_owned(),
        message: error.user_message().to_owned(),
    }
}

#[tauri::command]
pub async fn refresh_all_feeds(
    window: tauri::Window,
    state: State<'_, AppState>,
) -> Result<FeedRefreshOutcome, AppError> {
    let library = state.library_path();
    let writer = crate::commands::require_writer(&state)?;
    let timeout_secs = *state.feed_timeout_secs.read().unwrap();
    let max_body_bytes = *state.feed_max_body_bytes.read().unwrap();
    let client = crate::fetch_client::build(
        state.network_proxy_port,
        *state.max_redirects.read().unwrap(),
        *state.referer_allowed.read().unwrap(),
        *state.gzip_allowed.read().unwrap(),
    );
    let (ids, bookmarked) = {
        let _indexing = state.indexing_reads.read().await;
        (
            get_feed_state_ids(&state).await?,
            get_bookmarked_ids(&state).await?,
        )
    };
    let results = feeds::refresh_all_feeds(
        &client,
        &library,
        &writer,
        &ids,
        &bookmarked,
        timeout_secs,
        max_body_bytes,
    )
    .await;
    let mut outcome = FeedRefreshOutcome::default();
    let mut saved = Vec::new();

    for (id, title, result) in results {
        match result {
            Ok((feed, created)) => {
                crate::events::emit_domain(
                    &window,
                    xaga_core::events::DomainEvent::FeedRefreshed(feed.clone()),
                );
                outcome.feeds.push(feed.clone());
                saved.push((feed, created));
            }

            Err(error) => {
                log::warn!("refresh_all_feeds: {}", error.log_summary());
                outcome
                    .failures
                    .push(feed_refresh_failure(id, title, &error));
            }
        }
    }

    // User-initiated CRUD: the user clicked Refresh and is waiting, so the new
    // articles of every refreshed feed are queued together, at Interactive priority.
    super::feed_ingest::queue_feeds_indexing(&state, saved, Tier::Maintenance);

    // One aggregate signal after the whole refresh completes, so list views re-fetch once
    // instead of once per feed. The per-feed `feed:refreshed` above still drives the sidebar's
    // per-feed unread-count patch.
    crate::events::emit_domain(&window, xaga_core::events::DomainEvent::FeedsRefreshed);

    Ok(outcome)
}

#[tauri::command]
pub async fn set_feed_favorite(
    id: String,
    favorited: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    super::favorites::set_favorite(
        xaga_core::favorites::FavoriteTarget::Feed { id },
        favorited,
        None,
        app,
        state,
    )
    .await
}

#[tauri::command]
pub async fn update_feed_settings(
    id: String,
    title: String,
    article_view: Option<ArticleView>,
    state: State<'_, AppState>,
) -> Result<Feed, AppError> {
    let _indexing = state.indexing_reads.read().await;
    let writer = crate::commands::require_writer(&state)?;
    let ids = get_feed_state_ids(&state).await?;

    let feed = writer
        .update_feed_settings(WriteTier::Interactive, id, title, article_view, ids)
        .await
        .map_err(AppError::from)?;

    // Update the row immediately and reuse the vector when its inputs are unchanged.
    state.enqueue(
        Tier::Interactive,
        Message::Upsert(Payload::Feed(feed.clone())),
    );

    Ok(feed)
}

#[tauri::command]
pub async fn remove_feed(url: String, state: State<'_, AppState>) -> Result<String, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let feed_id = feeds::url_to_feed_id(&url).map_err(AppError::from)?;
    writer
        .remove_feed(WriteTier::Interactive, feed_id.clone())
        .await
        .map_err(AppError::from)?;
    state.enqueue(
        Tier::Interactive,
        Message::SetFeedMembers {
            id: feed_id,
            members: Vec::new(),
        },
    );
    Ok(url)
}

#[tauri::command]
pub async fn list_entries(
    url: Option<String>,
    entity_filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<Entry>, AppError> {
    let library = state.library_path();
    let entity_filter = parse_entity_filter(entity_filter)?;

    // Feed membership comes from the saved Atom file in both browsing modes.
    let ids = feeds::list_entry_ids_with_writer(&library, url.as_deref(), state.writer().as_ref())
        .await
        .map_err(AppError::from)?;

    let indexing = state.indexing_reads.read().await;
    let entries = if state.document_indexing() {
        let db = state.embeddings_read.lock().unwrap().clone();
        let db =
            db.ok_or_else(|| AppError::Message("embeddings read handle unavailable".into()))?;
        db.list_entries_by_ids(&ids).await?
    } else {
        drop(indexing);
        xaga_core::persistence::entries::list_entries_from_files(
            &library,
            ids,
            state.writer().as_ref(),
        )
        .await
    };
    let mut entities = xaga_core::query::filter::filter_entities(entries, &entity_filter)
        .await
        .map_err(|e| e.to_string())?;
    xaga_core::query::filter::sort_entities(&mut entities);
    Ok(entities)
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    #[test]
    fn failures_retain_identity_and_safe_reason_without_diagnostics() {
        let error = feeds::FeedError::FeedParse("private parser fragment".into());
        let failure = feed_refresh_failure("id".into(), "Named feed".into(), &error);
        let value = serde_json::to_value(&failure).unwrap();
        assert_eq!(value["title"], "Named feed");
        assert_eq!(value["id"], "id");
        assert_eq!(value["code"], "feed:parse");
        assert_eq!(value["message"], error.user_message());
        assert!(!value.to_string().contains("private parser fragment"));
        let outcome = FeedRefreshOutcome {
            feeds: vec![],
            failures: vec![failure],
        };
        assert_eq!(
            serde_json::to_value(outcome).unwrap()["failures"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}
