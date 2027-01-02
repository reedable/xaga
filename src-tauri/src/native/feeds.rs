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
use xaga_core::persistence::feeds;
use xaga_core::types::Feed;

use crate::AppState;
use crate::error::AppError;

#[derive(Serialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "FeedImportResult"))]
pub(crate) struct ImportResult {
    pub added: Vec<Feed>,
    pub skipped: Vec<String>,
    pub failed: usize,
}

pub(crate) async fn import_feeds(
    app: &tauri::AppHandle<impl tauri::Runtime>,
    state: &AppState,
    file_path: &Path,
) -> Result<ImportResult, AppError> {
    let _library = crate::library_switch::LibraryUse::start(state)?;
    crate::commands::require_writer(state)?;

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

    let fetch = crate::commands::feed_ingest::FeedFetch::new(state).await?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut added: Vec<Feed> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut failed = 0;

    for raw in raw_urls {
        let normalized = match xaga_core::util::normalize_url(&raw) {
            Ok(u) => u,
            Err(e) => {
                log::warn!("import_feeds: invalid URL: {e}");
                failed += 1;
                continue;
            }
        };

        if !seen.insert(normalized.clone()) {
            skipped.push(normalized);
            continue;
        }

        // Each feed's articles are queued as soon as it is fetched, without waiting
        // for the later feeds.
        match crate::commands::feed_ingest::add_feed_and_index(
            app,
            state,
            &fetch,
            &raw,
            None,
            xaga_core::embeddings::Tier::Maintenance,
        )
        .await
        {
            Ok(feed) => {
                added.push(feed);
            }
            Err(e) => {
                log::warn!("import_feeds: failed to add a feed: {}", e.code());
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
    let _library = crate::library_switch::LibraryUse::start(state)?;
    let library = state.library_path();

    // The file lists addresses and titles, so it needs no counts.
    let ids = feeds::FeedStateIds::default();
    let feed_list = feeds::list_feeds_with_writer(&library, &ids, state.writer().as_ref())
        .await
        .map_err(AppError::from)?;

    let titles: Vec<String> = feed_list.iter().map(|f| f.title_text()).collect();
    let pairs: Vec<(&str, &str)> = feed_list
        .iter()
        .zip(&titles)
        .map(|(f, title)| (f.url.as_str(), title.as_str()))
        .collect();

    let opml = xaga_core::persistence::opml::build_opml(&pairs);

    tokio::fs::write(file_path, opml)
        .await
        .map_err(|e| AppError::Message(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xaga_core::library::LibraryLocation;
    use xaga_core::{library, library_writer::LibraryWriter};

    /// The test state's proxy refuses connections, so a feed with a valid address is
    /// saved but not fetched, and also counts as failed.
    #[tokio::test]
    async fn import_saves_only_feeds_with_web_addresses() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        let state = crate::test_app_state::test_state(path.into());
        let writer = LibraryWriter::start(
            LibraryLocation::local(path),
            library::acquire_lock(&LibraryLocation::local(path)).unwrap(),
        );
        state.library.write().unwrap().writer = Some(writer.clone());
        let file = path.join("feeds.opml");
        std::fs::write(
            &file,
            r#"<opml version="2.0"><body>
                <outline type="rss" xmlUrl="file:///private/feed.xml"/>
                <outline type="rss" xmlUrl="https://example.org/first.xml"/>
                <outline type="rss" xmlUrl="javascript:void(0)"/>
                <outline type="rss" xmlUrl="not an address"/>
                <outline type="rss" xmlUrl="http://example.org/second.xml"/>
            </body></opml>"#,
        )
        .unwrap();

        let result = import_feeds(tauri::test::mock_app().handle(), &state, &file)
            .await
            .unwrap();
        assert!(result.added.is_empty());
        assert!(result.skipped.is_empty());
        assert_eq!(result.failed, 5);

        let saved = feeds::list_feeds(path, &Default::default()).await.unwrap();
        let mut urls: Vec<_> = saved.iter().map(|feed| feed.url.as_str()).collect();
        urls.sort_unstable();
        assert_eq!(
            urls,
            [
                "https://example.org/first.xml",
                "https://example.org/second.xml"
            ]
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn export_names_feeds_as_the_user_sees_them() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        let state = crate::test_app_state::test_state(path.into());
        let writer = LibraryWriter::start(
            LibraryLocation::local(path),
            library::acquire_lock(&LibraryLocation::local(path)).unwrap(),
        );
        state.library.write().unwrap().writer = Some(writer.clone());
        let file = path.join("feeds.opml");
        std::fs::write(
            &file,
            r#"<opml version="2.0"><body>
                <outline type="rss" xmlUrl="https://example.org/feed.xml"/>
            </body></opml>"#,
        )
        .unwrap();
        import_feeds(tauri::test::mock_app().handle(), &state, &file)
            .await
            .unwrap();
        let saved = feeds::list_feeds(path, &Default::default()).await.unwrap();
        writer
            .update_feed_settings(
                xaga_core::library_writer::Tier::Interactive,
                saved[0].id.clone(),
                "News <local>".into(),
                None,
                Default::default(),
            )
            .await
            .unwrap();

        export_feeds(&state, &file).await.unwrap();
        let exported = std::fs::read_to_string(&file).unwrap();
        assert!(exported.contains("News &lt;local&gt;"), "{exported}");
        assert!(!exported.contains("&amp;lt;"), "{exported}");
        writer.shutdown().await;
    }
}
