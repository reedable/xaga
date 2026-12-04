//! Feed OPML import/export, orchestrated entirely on the native side.
//!
//! These are NOT `#[tauri::command]`s: they take no path from the webview.
//! The menu handler opens the file dialog in Rust (`super::import_feeds_dialog`
//! / `export_feeds_dialog`) and calls these directly, so a compromised renderer
//! has no invoke door to reach them (see docs/architecture/security/command_surface.md).
//! The write-then-enqueue orchestration stays in this layer per
//! docs/architecture/runtime/layer_ownership.md.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use xaga_core::embeddings::Tier;
use xaga_core::persistence::feeds;
use xaga_core::types::Feed;

use crate::error::AppError;
use crate::{AppState, get_bookmarked_ids, get_unread_ids};

#[derive(Serialize, Clone)]
pub(crate) struct ImportResult {
    pub added: Vec<Feed>,
    pub skipped: Vec<String>,
    pub failed: usize,
}

pub(crate) async fn import_feeds(
    state: &AppState,
    file_path: &Path,
) -> Result<ImportResult, AppError> {
    let library = state.library_path();
    let writer = crate::commands::require_writer(state)?;

    let max_bytes = *state.import_max_bytes.read().unwrap();
    let metadata = tokio::fs::metadata(file_path)
        .await
        .map_err(|e| e.to_string())?;
    if metadata.len() > max_bytes {
        log::warn!(
            "import file is {} bytes, exceeding the {} byte limit",
            metadata.len(),
            max_bytes
        );
        return Err(AppError::ImportTooLarge);
    }

    let xml = tokio::fs::read_to_string(file_path)
        .await
        .map_err(|e| e.to_string())?;

    let raw_urls = xaga_core::persistence::opml::parse_opml(&xml).map_err(|e| e.to_string())?;

    let timeout_secs = *state.feed_timeout_secs.read().unwrap();
    let max_body_bytes = *state.feed_max_body_bytes.read().unwrap();
    let client = crate::fetch_client::build(
        state.network_proxy_port,
        *state.max_redirects.read().unwrap(),
        *state.referer_allowed.read().unwrap(),
        *state.gzip_allowed.read().unwrap(),
    );
    let (unread, bookmarked) = {
        let _indexing = state.indexing_reads.read().await;
        (
            get_unread_ids(state).await?,
            get_bookmarked_ids(state).await?,
        )
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut added: Vec<Feed> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut failed = 0;

    for raw in raw_urls {
        let normalized = match xaga_core::util::normalize_url(&raw) {
            Ok(u) => u,
            Err(e) => {
                log::warn!("import_feeds: invalid URL {raw:?}: {e}");
                failed += 1;
                continue;
            }
        };

        if !seen.insert(normalized.clone()) {
            skipped.push(normalized);
            continue;
        }

        match feeds::add_feed(
            &client,
            &library,
            &writer,
            &raw,
            &unread,
            &bookmarked,
            timeout_secs,
            max_body_bytes,
        )
        .await
        {
            Ok((feed, created)) => {
                // User-initiated CRUD (OPML import): the user is waiting, so the entry upsert
                // rides Interactive (T1); its embedding follows to Regular via `embed_follow`,
                // per the priority definitions in the service's `run_loop`.
                for article in created {
                    state.enqueue_entry(Tier::Interactive, article).await;
                }
                added.push(feed);
            }
            Err(e) => {
                log::warn!("import_feeds: failed to add {normalized:?}: {e}");
                failed += 1;
            }
        }
    }

    Ok(ImportResult {
        added,
        skipped,
        failed,
    })
}

pub(crate) async fn export_feeds(state: &AppState, file_path: &Path) -> Result<(), AppError> {
    let library = state.library_path();

    let unread = {
        let _indexing = state.indexing_reads.read().await;
        get_unread_ids(state).await?
    };
    let feed_list = feeds::list_feeds_with_writer(&library, &unread, state.writer().as_ref())
        .await
        .map_err(AppError::from)?;

    let pairs: Vec<(&str, &str)> = feed_list
        .iter()
        .map(|f| (f.url.as_str(), f.title.as_str()))
        .collect();

    let opml = xaga_core::persistence::opml::build_opml(&pairs);

    tokio::fs::write(file_path, opml)
        .await
        .map_err(|e| AppError::Message(e.to_string()))
}
