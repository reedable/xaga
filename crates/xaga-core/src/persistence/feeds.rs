//! Feeds persistence: the `.atom` boundary for feeds and their entry membership.
//! Collapsed from the former `feeds/{mod,feed,feed_entry}.rs` split into one module.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use futures::StreamExt as _;
use thiserror::Error;

use crate::{
    atom::{
        Atom, AtomEntry, FeedHtml, apply_incoming, atom_to_entry, atom_to_feed, atom_to_xml,
        count_feed_entries_in, entry_ids, feed_created_at, feed_to_atom, parse_atom,
        parse_incoming_atom, sanitize_incoming, self_link_url, set_feed_created_at, set_title,
        unread_entries,
    },
    domain::Knowable,
    embeddings::{EmbeddingsDb, EmbeddingsError},
    fs::FileStamp,
    html_text::escape_html,
    library_writer::{LibraryWriter, Tier as WriteTier, WriteToken},
    types::{ArticleView, Entry, Feed},
    util::{is_web_url, normalize_url, url_hash12},
};

/// How many feeds one refresh fetches and saves at once. Each can hold a response body and
/// copies of it, also while DOMPurify runs, so this also bounds the memory a refresh uses.
const REFRESH_CONCURRENCY: usize = 8;

/// The indexed article IDs a Feed's counts join with its Atom entries. The Atom file
/// stores no read state or Saved state, so both come from the index.
#[derive(Debug, Clone, Default)]
pub struct FeedStateIds {
    pub unread: HashSet<String>,
    pub saved: HashSet<String>,
    /// The index could not be read. Feeds then report their counts as unknown.
    pub unknown: bool,
}

/// A Feed's unread and Saved articles outside Trash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FeedCount {
    pub(crate) unread: usize,
    pub(crate) saved: usize,
}

/// What the index records about the Feeds, by Feed ID.
#[derive(Debug)]
pub struct IndexedFeeds {
    /// A Feed that is absent has neither unread nor Saved articles.
    counts: HashMap<String, FeedCount>,
    /// Each Feed as its file was when it was indexed. Feeds without saved details are absent.
    feeds: HashMap<String, Feed>,
}

/// Where [`list_counted_feeds`] gets its unread and Saved counts.
#[derive(Debug)]
pub enum FeedCounts {
    Indexed(IndexedFeeds),
    /// The index does not record every article's Feeds yet, so these IDs are matched
    /// with the articles in each Feed file.
    Files(FeedStateIds),
    /// The index cannot be used.
    Unknown,
}

/// Reads the counts of every Feed in one scan of the index, and the details of each Feed.
/// Until recovery has recorded the Feeds of every article, reads the article IDs to match
/// with the Feed files instead.
pub async fn read_feed_counts(
    db: &EmbeddingsDb,
) -> std::result::Result<FeedCounts, EmbeddingsError> {
    if let Some(counts) = db.count_feeds().await? {
        let rows = db.feed_rows().await?;
        let feeds = rows
            .into_iter()
            .filter_map(|(id, row)| Some((id, row.into_feed()?)))
            .collect();
        return Ok(FeedCounts::Indexed(IndexedFeeds { counts, feeds }));
    }
    let (unread, saved) = tokio::try_join!(db.unread_ids(), db.saved_ids())?;
    Ok(FeedCounts::Files(FeedStateIds {
        unread,
        saved,
        unknown: false,
    }))
}

// ── Shared error + result ────────────────────────────────────────────────────

/// Status code the app shell's network proxy answers with when it refuses a
/// plaintext `http://` request because the HTTP-allowed setting is off.
/// Non-standard on purpose — see
/// docs/architecture/security/fetching_remote_content.md, "Plaintext HTTP
/// enforcement." Produced in `network_proxy.rs`; consumed here by [`fetch_xml`].
pub(crate) const HTTP_BLOCKED_STATUS: u16 = 470;

#[derive(Debug, Error)]
pub enum FeedError {
    #[error("invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("the address is not HTTP or HTTPS")]
    UnsupportedScheme,
    #[error("HTTP error fetching {url}: {source}")]
    Http {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Atom parse error: {0}")]
    AtomParse(String),
    #[error("feed parse error: {0}")]
    FeedParse(String),
    #[error("feed not found: {0}")]
    NotFound(String),
    #[error("feed missing self link: {0}")]
    MissingSelfLink(String),
    #[error("response body for {url} exceeded {max_bytes} bytes")]
    BodyTooLarge { url: String, max_bytes: u64 },
    #[error("plaintext HTTP fetch blocked by the \"HTTP allowed\" setting: {url}")]
    HttpBlocked { url: String },
    #[error("saved feed {id} could not refresh: {source}")]
    SavedRefresh { id: String, source: Box<FeedError> },
    #[error("library writer: {0}")]
    Writer(String),
}

impl FeedError {
    // Stable code the UI matches on — generated into the UI's `ERROR_CODE`.
    crate::error_codes! {
        pub,
        FeedError::InvalidUrl(_) | FeedError::UnsupportedScheme => "feed:invalid-url",
        FeedError::Http { .. } => "feed:http",
        FeedError::Io(_) => "feed:io",
        FeedError::AtomParse(_) => "feed:atom-parse",
        FeedError::FeedParse(_) => "feed:parse",
        FeedError::NotFound(_) => "feed:not-found",
        FeedError::MissingSelfLink(_) => "feed:missing-self-link",
        FeedError::BodyTooLarge { .. } => "feed:body-too-large",
        FeedError::HttpBlocked { .. } => "feed:http-blocked",
        FeedError::Writer(_) => "feed:writer",
        FeedError::SavedRefresh { .. } => "feed:saved-refresh",
    }

    /// The failure for logs, which must not name the Feed or quote its content.
    pub fn log_summary(&self) -> String {
        match self {
            FeedError::Http { source, .. } => {
                let kind = if source.is_timeout() {
                    "timed out".to_owned()
                } else if source.is_connect() {
                    "could not connect".to_owned()
                } else if let Some(status) = source.status() {
                    format!("status {}", status.as_u16())
                } else {
                    "request failed".to_owned()
                };
                format!("{}: {kind}", self.code())
            }
            FeedError::Io(error) => format!("{}: {}", self.code(), error.kind()),
            FeedError::BodyTooLarge { max_bytes, .. } => {
                format!("{}: limit {max_bytes} bytes", self.code())
            }
            FeedError::SavedRefresh { source, .. } => {
                format!("{}: {}", self.code(), source.log_summary())
            }
            _ => self.code().to_owned(),
        }
    }

    /// User-safe message (no URLs or parser fragments). Full detail stays in `Display`.
    pub fn user_message(&self) -> &'static str {
        match self {
            FeedError::InvalidUrl(_) | FeedError::UnsupportedScheme => {
                "This feed's address is invalid."
            }
            FeedError::Http { .. } => "Couldn't reach this feed.",
            FeedError::Io(_) => "Couldn't read or write feed data.",
            FeedError::AtomParse(_) | FeedError::FeedParse(_) => "This feed couldn't be read.",
            FeedError::NotFound(_) => "This feed could not be found.",
            FeedError::MissingSelfLink(_) => "This feed is missing required information.",
            FeedError::BodyTooLarge { .. } => "This feed's response was too large.",
            FeedError::HttpBlocked { .. } => "This feed uses insecure HTTP, which is turned off.",
            FeedError::Writer(_) => "Couldn't save feed changes.",
            FeedError::SavedRefresh { .. } => {
                "The Feed was saved, but its articles couldn't be refreshed. Retry to refresh it."
            }
        }
    }
}

/// FIXME Untangle FeedError for least visibility
pub(crate) type Result<T> = std::result::Result<T, FeedError>;

fn validate_lookup(id: &str) -> Result<()> {
    if !super::entries::is_safe_id(id) {
        return Err(FeedError::AtomParse("invalid lookup identity".into()));
    }
    Ok(())
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Derive a deterministic ID from a feed URL.
/// Pure/sync — no I/O.
pub fn url_to_feed_id(url: &str) -> Result<String> {
    let normalized = normalize_url(url).map_err(FeedError::InvalidUrl)?;
    Ok(url_hash12(&normalized))
}

/// Add a feed by URL. For an already-present feed, just refreshes it. For a new feed, builds the
/// entry-less domain [`Feed`], serializes it via `feed_to_atom`, fetches and merges in memory, then
/// commits once. If either the fetch/merge or the commit fails, the seeded (entry-less) `.atom` is
/// still written so the feed exists and can be refreshed later, and the original error is propagated.
/// Idempotent: re-adding an existing feed just refreshes it. A new feed whose address is not HTTP
/// or HTTPS is rejected without saving anything.
#[allow(clippy::too_many_arguments)]
pub async fn add_feed<F: Future<Output = std::result::Result<FeedHtml, String>>>(
    client: &reqwest::Client,
    library_dir: &Path,
    writer: &LibraryWriter,
    url: &str,
    ids: &FeedStateIds,
    _bookmarked: &HashSet<String>,
    timeout_secs: u64,
    max_body_bytes: u64,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<(Feed, Vec<Entry>)> {
    // Normalization defines identity, but www and trailing slashes can change
    // the server response. Keep the supplied address for network requests.
    let (url, id, path) = feed_location(library_dir, url)?;

    crate::fs::create_dir_all_async(crate::library::feeds_dir(library_dir)).await?;

    if crate::fs::exists(&path) {
        return refresh_feed(
            client,
            library_dir,
            writer,
            &id,
            Some(&url),
            ids,
            timeout_secs,
            max_body_bytes,
            sanitize,
        )
        .await;
    }

    if !is_web_url(&url) {
        return Err(FeedError::UnsupportedScheme);
    }

    // New feed: serialize the entry-less domain Feed via atom.rs. Keep this seed so that, on any
    // later failure (fetch/merge or commit), a valid `.atom` is still persisted — the feed exists
    // and is refreshable, and the merge work just retries on the next refresh. The seed is the
    // entry-less atom, which serializes even when a merged entry would not. A seed commit is
    // `commit_via_writer` with no new entries (just the `.atom`), so even the fallback goes
    // through the feed lane.
    let empty_atom = seed_atom(id.clone(), url.clone());

    let mut atom = empty_atom.clone();

    let new_entries = match fetch_and_merge(
        client,
        &mut atom,
        &id,
        timeout_secs,
        max_body_bytes,
        sanitize,
    )
    .await
    {
        Ok(entries) => entries,
        Err(e) => {
            commit_via_writer(writer, &id, &empty_atom, Vec::new(), false).await?;
            return Err(FeedError::SavedRefresh {
                id,
                source: Box::new(e),
            });
        }
    };

    match commit_via_writer(writer, &id, &atom, new_entries, false).await {
        Ok((atom, created)) => {
            let created_at = created_at(&path, &atom.atom);
            let feed = atom.into_feed(&id, ids, created_at);
            Ok((project_saved_feed(library_dir, feed).await, created))
        }
        Err(e) => {
            commit_via_writer(writer, &id, &empty_atom, Vec::new(), false).await?;
            Err(FeedError::SavedRefresh {
                id,
                source: Box::new(e),
            })
        }
    }
}

/// The rows of a saved feed's list, built from its `.atom` without the index, so a
/// feed that was just added can show its articles before they are indexed. Rows are
/// unread, not a favorite and uncolored, in document order, once per article. An article
/// whose file is no longer in the library, as in Trash, is omitted.
pub async fn list_atom_entries(
    library_dir: &Path,
    id: &str,
    writer: Option<&LibraryWriter>,
) -> Result<Vec<Entry>> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);
    if !crate::fs::try_exists(&path).await? {
        return Err(FeedError::NotFound(id.to_string()));
    }
    let atom = super::identity::read_atom(&path, writer).await?;
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for row in unread_entries(&atom) {
        let saved = crate::fs::try_exists(crate::library::entry_path(library_dir, &row.id)).await?;
        if saved && seen.insert(row.id.clone()) {
            rows.push(row);
        }
    }
    Ok(rows)
}

/// The address to fetch, the feed's ID and its saved `.atom` path for a supplied URL.
fn feed_location(library_dir: &Path, raw: &str) -> Result<(String, String, std::path::PathBuf)> {
    let url = fetch_url(raw)?;
    let id = url_to_feed_id(&url)?;
    let path = crate::library::feed_path(library_dir, &id);
    Ok((url, id, path))
}

/// Whether adding `url` finds its feed already saved, in which case [`add_feed`]
/// refreshes it.
pub fn is_saved_feed(library_dir: &Path, url: &str) -> Result<bool> {
    Ok(crate::fs::exists(feed_location(library_dir, url)?.2))
}

fn fetch_url(raw: &str) -> Result<String> {
    let mut url = url::Url::parse(raw.trim())?;
    if url.scheme() == "http" {
        let _ = url.set_scheme("https");
    }
    url.set_fragment(None);
    Ok(url.to_string())
}

fn seed_atom(id: String, url: String) -> Atom {
    feed_to_atom(&Feed {
        article_view: None,
        id,
        url,
        title: String::new(),
        created_at: String::new(),
        updated_at: None,
        summary: None,
        is_favorite: false,
        entry_count: 0,
        unread_count: 0,
        saved_count: 0,
        count_pending: false,
        members: vec![],
        member_ids: Default::default(),
        file: Default::default(),
    })
}

/// Re-fetch a feed by ID: read and parse the `.atom`, fetch + merge in memory, then commit.
/// Returns the summary and the Articles created, so the caller can enqueue them for indexing.
/// Plain ingestion — persistence only.
#[allow(clippy::too_many_arguments)]
async fn refresh_feed<F: Future<Output = std::result::Result<FeedHtml, String>>>(
    client: &reqwest::Client,
    library_dir: &Path,
    writer: &LibraryWriter,
    id: &str,
    url: Option<&str>,
    ids: &FeedStateIds,
    timeout_secs: u64,
    max_body_bytes: u64,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<(Feed, Vec<Entry>)> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);

    if !crate::fs::exists(&path) {
        return Err(FeedError::NotFound(id.to_string()));
    }

    let mut existing = super::identity::read_atom(&path, Some(writer)).await?;
    let created_at = created_at(&path, &existing);
    if let Some(url) = url {
        crate::atom::set_self_link_url(&mut existing, url);
    }

    let saved_refresh_error = |source| FeedError::SavedRefresh {
        id: id.to_owned(),
        source: Box::new(source),
    };
    let new_entries = fetch_and_merge(
        client,
        &mut existing,
        id,
        timeout_secs,
        max_body_bytes,
        sanitize,
    )
    .await
    .map_err(saved_refresh_error)?;
    let (saved, created) = commit_via_writer(writer, id, &existing, new_entries, true)
        .await
        .map_err(saved_refresh_error)?;

    let feed = saved.into_feed(id, ids, created_at);
    Ok((project_saved_feed(library_dir, feed).await, created))
}

#[allow(clippy::too_many_arguments)]
pub async fn refresh_saved_feed<F: Future<Output = std::result::Result<FeedHtml, String>>>(
    client: &reqwest::Client,
    library_dir: &Path,
    writer: &LibraryWriter,
    id: &str,
    ids: &FeedStateIds,
    timeout_secs: u64,
    max_body_bytes: u64,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<(Feed, Vec<Entry>)> {
    refresh_feed(
        client,
        library_dir,
        writer,
        id,
        None,
        ids,
        timeout_secs,
        max_body_bytes,
        sanitize,
    )
    .await
}

/// Fetch a feed's live XML from its self-link, pass its HTML through `sanitize`, and merge new
/// entries into `existing` in memory. When sanitizing fails, `existing` does not change.
/// No writes — the caller owns persistence (`commit_feed`). Returns the newly-added entries.
async fn fetch_and_merge<F: Future<Output = std::result::Result<FeedHtml, String>>>(
    client: &reqwest::Client,
    atom: &mut Atom,
    id: &str,
    timeout_secs: u64,
    max_body_bytes: u64,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Result<Vec<AtomEntry>> {
    let url = self_link_url(atom).ok_or_else(|| FeedError::MissingSelfLink(id.to_string()))?;
    // The request's timeout runs while its future waits to be polled. On its own task, a
    // fetch does not time out because another feed is being parsed.
    let client = client.clone();
    let fetch =
        tokio::spawn(async move { fetch_xml(&client, &url, timeout_secs, max_body_bytes).await });
    let incoming_xml = fetch.await.map_err(std::io::Error::from)??;
    let mut incoming = parse_incoming_atom(&incoming_xml).map_err(FeedError::FeedParse)?;
    sanitize_incoming(&mut incoming, sanitize)
        .await
        .map_err(FeedError::FeedParse)?;
    Ok(apply_incoming(atom, incoming, id))
}

/// Commit a fetched+merged feed through the library writer, Regular-tier (re-derivable,
/// droppable at shutdown). Each new entry is created on ITS OWN lane (create-if-absent,
/// atomic against a concurrent create from another feed carrying the same entry, or a
/// user's write to that entry), and only once every entry has landed is the `.atom`
/// written on the feed lane — preserving the entries-before-atom ordering invariant.
/// Per-entry write failures are logged and skipped (best-effort, as before); an `.atom`
/// write failure fails the commit.
async fn commit_via_writer(
    writer: &LibraryWriter,
    id: &str,
    atom: &Atom,
    new_entries: Vec<AtomEntry>,
    require_exists: bool,
) -> Result<(SavedAtom, Vec<Entry>)> {
    let mut created = Vec::new();
    let suppression = std::sync::Arc::new(crate::library_writer::FeedSuppression::new(id.into()));
    for atom_entry in &new_entries {
        let entry = atom_to_entry(atom, atom_entry);
        let url = entry.url;
        if url.is_empty() {
            continue;
        }
        match writer
            .write_feed_entry(
                WriteTier::Regular,
                Some(suppression.clone()),
                url.clone(),
                entry.title,
                entry.published_at,
                entry.updated_at,
                entry.summary,
            )
            .await
        {
            Ok(Some(article)) => created.push(article),
            Ok(None) => {} // already existed — left untouched
            Err(e) => log::warn!("feed commit: entry not saved: {}", e.code()),
        }
    }
    let saved = writer
        .write_feed_atom(
            WriteTier::Regular,
            id.to_string(),
            atom.clone(),
            require_exists,
        )
        .await
        .map_err(|e| FeedError::Writer(e.to_string()))?;
    let saved = saved.unwrap_or_else(|| SavedAtom {
        atom: atom.clone(),
        file: None,
    });
    Ok((saved, created))
}

/// A Feed's contents after a write.
pub(crate) struct SavedAtom {
    pub(crate) atom: Atom,
    /// The file that holds them, or `None` if the Feed was removed instead.
    file: Option<FileStamp>,
}

impl SavedAtom {
    /// The Feed with the article IDs it lists.
    fn into_feed(self, id: &str, ids: &FeedStateIds, created_at: String) -> Feed {
        let mut feed = atom_to_feed_with_ids(id, &self.atom, ids, created_at);
        feed.member_ids = Knowable::Known(entry_ids(&self.atom));
        feed.file = Knowable::from_source(self.file);
        feed
    }
}

/// Write a feed's `.atom` file. Invoked by the writer's `WriteFeedAtom` op, on the feed
/// lane, after all of the feed's entries have been committed (the ordering invariant now
/// lives in `commit_via_writer`, which awaits the entry writes before this). When
/// `require_exists` is set (a refresh), skip the write if the feed file is gone — the user
/// removed it during the network fetch, and the refresh must not resurrect it. The check
/// and the write are atomic on the feed lane, serialized against `delete_feed`.
pub(crate) async fn write_feed_atom(
    library_dir: &Path,
    id: &str,
    atom: &Atom,
    require_exists: bool,
    token: WriteToken,
) -> Result<Option<SavedAtom>> {
    if require_exists && !crate::fs::try_exists(crate::library::feed_path(library_dir, id)).await? {
        log::info!("feed refresh: a feed was removed during fetch — not resurrecting");
        return Ok(None);
    }
    write_atom_atomic(library_dir, id, atom, true, token)
        .await
        .map(Some)
}

/// Re-fetch all feeds, up to [`REFRESH_CONCURRENCY`] at once. Per-feed errors are collected
/// rather than propagated early. The results are in the order the feeds were read.
#[allow(clippy::too_many_arguments)]
pub async fn refresh_all_feeds<F: Future<Output = std::result::Result<FeedHtml, String>>>(
    client: &reqwest::Client,
    library_dir: &Path,
    writer: &LibraryWriter,
    ids: &FeedStateIds,
    _bookmarked: &HashSet<String>,
    timeout_secs: u64,
    max_body_bytes: u64,
    sanitize: &impl Fn(FeedHtml) -> F,
) -> Vec<(String, String, Result<(Feed, Vec<Entry>)>)> {
    // Walk + parse each `.atom` once; the parsed feed flows straight into the refresh, so we
    // never re-read the file it was just walked from.
    let mut feeds: Vec<(String, String, Atom)> = Vec::new();

    super::walk::for_each_atom_with_writer(
        &crate::library::feeds_dir(library_dir),
        "Feed refresh discovery",
        |path, feed| {
            feeds.push((
                crate::util::entity_id(&path),
                created_at(&path, &feed),
                feed,
            ));
        },
        Some(writer),
    )
    .await;

    let refreshes = feeds.into_iter().enumerate().map(
        |(position, (id, created_at, mut existing))| async move {
            let title = existing.title().value.clone();
            let result: Result<(Feed, Vec<Entry>)> = async {
                let new_entries = fetch_and_merge(
                    client,
                    &mut existing,
                    &id,
                    timeout_secs,
                    max_body_bytes,
                    sanitize,
                )
                .await?;
                let (saved, created) =
                    commit_via_writer(writer, &id, &existing, new_entries, true).await?;
                Ok((
                    project_favorite(library_dir, saved.into_feed(&id, ids, created_at)).await?,
                    created,
                ))
            }
            .await;
            (position, (id, title, result))
        },
    );
    // `buffered` would keep the order, but a slow feed would then hold back new ones.
    let mut results: Vec<_> = futures::stream::iter(refreshes)
        .buffer_unordered(REFRESH_CONCURRENCY)
        .collect()
        .await;
    results.sort_unstable_by_key(|(position, _)| *position);
    results.into_iter().map(|(_, result)| result).collect()
}

/// List all feeds on disk, parsed from their Atom XML.
pub async fn list_feeds(library_dir: &Path, ids: &FeedStateIds) -> Result<Vec<Feed>> {
    list_feeds_with_writer(library_dir, ids, None).await
}

pub async fn list_feeds_with_writer(
    library_dir: &Path,
    ids: &FeedStateIds,
    writer: Option<&LibraryWriter>,
) -> Result<Vec<Feed>> {
    let summarize = |atom: &Atom| {
        (
            count_feed_entries_in(atom, &ids.unread),
            count_feed_entries_in(atom, &ids.saved),
        )
    };
    let (mut feeds, _) = discover_feeds(
        library_dir,
        None,
        Some(&summarize),
        false,
        writer,
        "Feed discovery",
    )
    .await?;
    for feed in &mut feeds {
        feed.count_pending = ids.unknown;
    }
    Ok(feeds)
}

/// Lists every saved Feed with `counts`. The Feed files name the Feeds. The index gives the
/// details of each Feed whose file has not changed since it was indexed, and only the
/// other files are parsed.
pub async fn list_counted_feeds(
    library_dir: &Path,
    counts: &FeedCounts,
    writer: Option<&LibraryWriter>,
) -> Result<Vec<Feed>> {
    let counts = match counts {
        FeedCounts::Files(ids) => return list_feeds_with_writer(library_dir, ids, writer).await,
        FeedCounts::Indexed(indexed) => Some(indexed),
        FeedCounts::Unknown => None,
    };
    let indexed = counts.map(|indexed| &indexed.feeds);
    let (mut feeds, _) =
        discover_feeds(library_dir, indexed, None, false, writer, "Feed discovery").await?;
    for feed in &mut feeds {
        feed.count_pending = counts.is_none();
        let count = counts.and_then(|indexed| indexed.counts.get(&feed.id));
        let count = count.copied().unwrap_or_default();
        feed.unread_count = count.unread;
        feed.saved_count = count.saved;
    }
    Ok(feeds)
}

fn atom_to_feed_with_ids(id: &str, atom: &Atom, ids: &FeedStateIds, created_at: String) -> Feed {
    let mut feed = atom_to_feed(
        id,
        atom,
        count_feed_entries_in(atom, &ids.unread),
        count_feed_entries_in(atom, &ids.saved),
        created_at,
    );
    feed.count_pending = ids.unknown;
    feed
}

fn file_created_at(path: &Path) -> std::io::Result<String> {
    let created = crate::fs::metadata(path)?.created()?;
    Ok(chrono::DateTime::<chrono::Utc>::from(created).to_rfc3339())
}

fn created_at(path: &Path, atom: &Atom) -> String {
    feed_created_at(atom)
        .map(str::to_owned)
        .unwrap_or_else(|| file_created_at(path).unwrap_or_default())
}

pub(crate) fn preserve_created_at(
    path: &Path,
    saved_created_at: Option<&str>,
    replacement: &mut Atom,
) -> Result<()> {
    let created_at = match saved_created_at {
        Some(date) => date.to_owned(),
        None => match file_created_at(path) {
            Ok(date) => date,
            Err(error) if error.kind() == std::io::ErrorKind::Unsupported => return Ok(()),
            Err(error) => return Err(error.into()),
        },
    };
    set_feed_created_at(replacement, &created_at);
    Ok(())
}

/// Counts a parsed Feed's unread and Saved entries, in that order.
type FeedCountVisitor<'a> = dyn Fn(&Atom) -> (usize, usize) + Sync + 'a;

/// Every saved Feed. A Feed in `indexed` is used as it is while its file is unchanged, and
/// every other file is parsed. With `with_members`, each parsed Feed carries the article
/// IDs its `.atom` lists in [`Feed::member_ids`].
pub(crate) async fn discover_feeds(
    library_dir: &Path,
    indexed: Option<&HashMap<String, Feed>>,
    summarize: Option<&FeedCountVisitor<'_>>,
    with_members: bool,
    writer: Option<&LibraryWriter>,
    operation: &str,
) -> Result<(Vec<Feed>, crate::fs::WalkOutcome)> {
    let mut feeds: Vec<Feed> = Vec::new();
    let mut current: Vec<Feed> = Vec::new();

    let outcome = super::walk::for_each_changed_atom(
        &crate::library::feeds_dir(library_dir),
        operation,
        |path, stamp| {
            let feed = indexed.and_then(|feeds| feeds.get(&crate::util::entity_id(path)));
            let feed = feed.filter(|feed| feed.file == Knowable::Known(stamp));
            current.extend(feed.cloned());
            feed.is_some()
        },
        |path, atom_feed, stamp| {
            let id = crate::util::entity_id(&path);
            let (unread_count, saved_count) = summarize.map_or((0, 0), |visit| visit(&atom_feed));
            let mut feed = atom_to_feed(
                &id,
                &atom_feed,
                unread_count,
                saved_count,
                created_at(&path, &atom_feed),
            );
            if with_members {
                feed.member_ids = Knowable::Known(entry_ids(&atom_feed));
            }
            feed.file = Knowable::Known(stamp);
            feeds.push(feed);
        },
        writer,
    )
    .await;
    feeds.append(&mut current);

    // The files are found in directory order; sort by id for a stable listing.
    let favorites = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?;
    let favorite_targets: std::collections::HashSet<_> = favorites.targets().into_iter().collect();
    for feed in &mut feeds {
        feed.is_favorite = favorite_targets.contains(&crate::favorites::FavoriteTarget::Feed {
            id: feed.id.clone(),
        });
    }
    feeds.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((feeds, outcome))
}

/// Read one feed from its authoritative Atom file and derive its current state.
pub(crate) async fn read_feed(
    library_dir: &Path,
    id: &str,
    ids: &FeedStateIds,
    _bookmarked: &HashSet<String>,
) -> Result<Feed> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);
    let xml = crate::fs::read_to_string_async(&path).await?;
    let feed = parse_atom(&xml).map_err(FeedError::AtomParse)?;
    crate::atom::resolve_local_id(&feed, &path).map_err(FeedError::AtomParse)?;
    project_favorite(
        library_dir,
        atom_to_feed_with_ids(id, &feed, ids, created_at(&path, &feed)),
    )
    .await
}

/// Update the title and article-view preference in one local Atom write.
pub(crate) async fn update_feed_settings(
    library_dir: &Path,
    id: &str,
    new_title: &str,
    article_view: Option<ArticleView>,
    ids: &FeedStateIds,
    token: WriteToken,
) -> Result<Feed> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);
    if !crate::fs::exists(&path) {
        return Err(FeedError::NotFound(id.to_string()));
    }
    let xml = crate::fs::read_to_string_async(&path).await?;
    let mut feed = parse_atom(&xml).map_err(FeedError::AtomParse)?;
    crate::atom::resolve_local_id(&feed, &path).map_err(FeedError::AtomParse)?;
    let created_at = created_at(&path, &feed);
    set_title(&mut feed, &escape_html(new_title));
    crate::atom::set_feed_article_view(&mut feed, article_view);
    let saved = write_atom_atomic(library_dir, id, &feed, false, token).await?;
    let mut feed = atom_to_feed_with_ids(id, &saved.atom, ids, created_at);
    feed.file = Knowable::from_source(saved.file);
    Ok(project_saved_feed(library_dir, feed).await)
}

pub(crate) async fn read_deleted_urls(
    library_dir: &Path,
    feed_id: &str,
) -> Result<HashSet<String>> {
    validate_lookup(feed_id)?;
    let path = crate::library::feed_path(library_dir, feed_id);
    match crate::fs::read_to_string_async(&path).await {
        Ok(raw) => {
            let atom = parse_atom(&raw).map_err(FeedError::AtomParse)?;
            crate::atom::resolve_local_id(&atom, &path).map_err(FeedError::AtomParse)?;
            Ok(crate::atom::deleted_urls(&atom))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(HashSet::new()),
        Err(error) => Err(error.into()),
    }
}

/// Marks the articles at `urls` deleted in a Feed. Returns the saved Feed if it listed any
/// of them.
pub(crate) async fn mark_articles_deleted(
    library_dir: &Path,
    feed_id: &str,
    urls: &HashSet<String>,
    token: WriteToken,
) -> Result<Option<Feed>> {
    validate_lookup(feed_id)?;
    let path = crate::library::feed_path(library_dir, feed_id);
    let raw = match crate::fs::read_to_string_async(&path).await {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut atom = parse_atom(&raw).map_err(FeedError::AtomParse)?;
    crate::atom::resolve_local_id(&atom, &path).map_err(FeedError::AtomParse)?;
    if !crate::atom::mark_articles_deleted(&mut atom, urls) {
        return Ok(None);
    }
    let created_at = created_at(&path, &atom);
    let contents = atom_to_xml(&atom).map_err(FeedError::AtomParse)?;
    crate::fs::write_atomic_async(path.clone(), contents, token).await?;
    let mut feed = atom_to_feed(feed_id, &atom, 0, 0, created_at);
    feed.file = Knowable::Known(FileStamp::read(&path).await?);
    Ok(Some(project_saved_feed(library_dir, feed).await))
}

/// Delete a feed (removes `{id}.atom`).
pub(crate) async fn delete_feed(library_dir: &Path, id: &str, token: WriteToken) -> Result<()> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);
    if !crate::fs::exists(&path) {
        return Err(FeedError::NotFound(id.to_string()));
    }
    let atom =
        parse_atom(&crate::fs::read_to_string_async(&path).await?).map_err(FeedError::AtomParse)?;
    crate::atom::resolve_local_id(&atom, &path).map_err(FeedError::AtomParse)?;
    token.ensure_owned()?;
    crate::fs::remove_file_async(&path).await?;
    Ok(())
}

/// Returns the membership id-set for `url` (one feed) or all feeds (`None`),
/// deduplicated. The `.atom` is the source of truth for feed membership; entry data
/// and state are fetched from LanceDB by the caller (see the `list_entries` command).
pub async fn list_entry_ids_with_writer(
    library_dir: &Path,
    url: Option<&str>,
    writer: Option<&LibraryWriter>,
) -> Result<Vec<String>> {
    let feeds_dir = crate::library::feeds_dir(library_dir);
    let mut ids = Vec::new();
    let mut seen = HashSet::new();

    match url {
        Some(url) => {
            let normalized = normalize_url(url)?;
            let id = url_to_feed_id(&normalized)?;
            let path = crate::library::feed_path(library_dir, &id);

            if !crate::fs::try_exists(&path).await? {
                return Err(FeedError::NotFound(id));
            }

            let feed = super::identity::read_atom(&path, writer).await?;
            crate::atom::resolve_local_id(&feed, &path).map_err(FeedError::AtomParse)?;
            for id in entry_ids(&feed) {
                if seen.insert(id.clone()) {
                    ids.push(id);
                }
            }
        }
        None => {
            super::walk::for_each_atom_with_writer(
                &feeds_dir,
                "Feed membership discovery",
                |_path, feed| {
                    for id in entry_ids(&feed) {
                        if seen.insert(id.clone()) {
                            ids.push(id);
                        }
                    }
                },
                writer,
            )
            .await;
        }
    }

    Ok(ids)
}

/// The usable author names the saved feeds hold for the article `id`, in source
/// order. Empty when no saved feed carries the article or it names no usable author.
pub async fn read_entry_authors(
    library_dir: &Path,
    id: &str,
    writer: Option<&LibraryWriter>,
) -> Vec<String> {
    let mut authors = None;
    super::walk::for_each_atom_with_writer(
        &crate::library::feeds_dir(library_dir),
        "Article byline lookup",
        |_path, feed| {
            if authors.is_none() {
                authors = crate::atom::entry_author_names(&feed, id).filter(|a| !a.is_empty());
            }
        },
        writer,
    )
    .await;
    authors.unwrap_or_default()
}

// ── Shared infrastructure (private) ──────────────────────────────────────────

async fn fetch_xml(
    client: &reqwest::Client,
    url: &str,
    timeout_secs: u64,
    max_body_bytes: u64,
) -> Result<String> {
    let response = client
        .get(url)
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .send()
        .await
        .map_err(|e| FeedError::Http {
            url: url.to_string(),
            source: e,
        })?;

    // The network proxy's "plaintext HTTP is disabled" refusal. Mapped before
    // error_for_status so it doesn't surface as a generic server 4xx.
    if response.status().as_u16() == HTTP_BLOCKED_STATUS {
        return Err(FeedError::HttpBlocked {
            url: url.to_string(),
        });
    }

    let mut response = response.error_for_status().map_err(|e| FeedError::Http {
        url: url.to_string(),
        source: e,
    })?;

    // Streamed read with a byte cap: bounds the memory a single response can
    // occupy. The `.timeout(...)` above spans this loop too — reqwest's total
    // request timeout runs until the body is fully read.
    let mut body: Vec<u8> = Vec::new();

    while let Some(chunk) = response.chunk().await.map_err(|e| FeedError::Http {
        url: url.to_string(),
        source: e,
    })? {
        if body.len() as u64 + chunk.len() as u64 > max_body_bytes {
            return Err(FeedError::BodyTooLarge {
                url: url.to_string(),
                max_bytes: max_body_bytes,
            });
        }
        body.extend_from_slice(&chunk);
    }

    // reqwest is built without the `charset` feature (default-features = false),
    // so the `.text()` this replaces decoded as lossy UTF-8; this preserves that.
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// Saves a Feed file and returns what it holds. Contents that are already saved are not
/// written again, so a refresh that finds nothing new leaves the indexed Feed current.
async fn write_atom_atomic(
    library_dir: &Path,
    id: &str,
    atom: &Atom,
    preserve_settings: bool,
    token: WriteToken,
) -> Result<SavedAtom> {
    validate_lookup(id)?;
    let path = crate::library::feed_path(library_dir, id);
    let mut atom = atom.clone();
    let mut previous = None;
    match crate::fs::read_to_string_async(&path).await {
        Ok(raw) => {
            let saved = parse_atom(&raw).map_err(FeedError::AtomParse)?;
            crate::atom::resolve_local_id(&saved, &path).map_err(FeedError::AtomParse)?;
            preserve_created_at(&path, feed_created_at(&saved), &mut atom)?;
            if preserve_settings {
                // The network fetch runs outside the Feed's writer lane.
                crate::atom::preserve_deleted_entries(&saved, &mut atom);
                if !saved.title().value.is_empty() {
                    atom.set_title(saved.title().clone());
                }
                crate::atom::set_feed_article_view(
                    &mut atom,
                    crate::atom::feed_article_view(&saved),
                );
            }
            previous = Some(raw);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    crate::atom::ensure_local_id(&mut atom, &path).map_err(FeedError::AtomParse)?;
    let buf = atom_to_xml(&atom).map_err(FeedError::AtomParse)?;
    if previous.is_some_and(|previous| previous.as_bytes() == buf) {
        token.ensure_owned()?;
    } else {
        crate::fs::write_atomic_async(path.clone(), buf, token).await?;
    }
    // Every write to this file runs on the Feed's lane, so this is the file just written.
    let file = Some(FileStamp::read(&path).await?);
    Ok(SavedAtom { atom, file })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    /// Writes a Feed whose file lists the articles at `https://example.test/<name>`.
    fn save_feed(library: &Path, feed: &str, articles: &[&str]) {
        let entries: String = articles
            .iter()
            .map(|name| {
                format!(
                    r#"<entry><id>{name}</id><title>{name}</title>
                    <link rel="alternate" href="https://example.test/{name}"/>
                    <updated>2026-01-01T00:00:00Z</updated></entry>"#
                )
            })
            .collect();
        let path = crate::library::feed_path(library, feed);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{feed}</id><title>{feed}</title>
                <updated>2026-01-01T00:00:00Z</updated>{entries}</feed>"#
            ),
        )
        .unwrap();
    }

    fn article(name: &str) -> String {
        url_hash12(&normalize_url(&format!("https://example.test/{name}")).unwrap())
    }

    fn index_row(id: String, kind: crate::types::Kind) -> crate::embeddings::EmbeddingEntry {
        crate::embeddings::EmbeddingEntry {
            id,
            kind,
            source: String::new(),
            title: String::new(),
            created_at: String::new(),
            published_at: String::new(),
            updated_at: String::new(),
            checksum: String::new(),
            reference: String::new(),
            color: String::new(),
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
            vector: None,
        }
    }

    #[tokio::test]
    async fn feed_counts_from_the_index_equal_those_from_the_files() {
        use crate::types::Kind;

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let saved = ["colored", "tagged", "annotated"];
        save_feed(library, "first", &["unread", "colored", "tagged", "plain"]);
        save_feed(library, "second", &["unread", "annotated", "trashed"]);
        save_feed(library, "unindexed", &["never-indexed"]);

        let entry = |name: &str| index_row(article(name), Kind::Entry);
        let mut unread = entry("unread");
        unread.is_unread = true;
        let mut colored = entry("colored");
        colored.color = "red".into();
        colored.is_unread = true;
        let mut tagged = entry("tagged");
        tagged.tags = vec!["46fa4a27-1ddf-448a-a5e6-95691a29c602".into()];
        let mut annotated = entry("annotated");
        annotated.entities = vec!["note".into()];
        let mut trashed = entry("trashed");
        trashed.is_unread = true;
        trashed.color = "red".into();
        trashed.is_trashed = true;
        // Neither an annotation's Feeds nor its flags count, whatever its row records.
        let mut note = index_row("note".into(), Kind::Annotation);
        note.reference = article("annotated");
        note.is_unread = true;
        note.feeds = vec!["second".into()];
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        db.create_batch(vec![
            unread,
            colored,
            tagged,
            annotated,
            trashed,
            entry("plain"),
            note,
        ])
        .await
        .unwrap();

        // Each Feed's ID, articles, unread articles and Saved articles.
        let expected = [
            ("first".to_owned(), 4, 2, 2),
            ("second".to_owned(), 3, 1, 1),
            ("unindexed".to_owned(), 1, 0, 0),
        ];
        let listed = async |counts: &FeedCounts| {
            list_counted_feeds(library, counts, None)
                .await
                .unwrap()
                .into_iter()
                .map(|feed| {
                    assert!(!feed.count_pending);
                    (
                        feed.id,
                        feed.entry_count,
                        feed.unread_count,
                        feed.saved_count,
                    )
                })
                .collect::<Vec<_>>()
        };
        let file_counts = async |db: &EmbeddingsDb| {
            let counts = read_feed_counts(db).await.unwrap();
            let FeedCounts::Files(ids) = &counts else {
                panic!("the Feed files must be counted")
            };
            let saved: HashSet<_> = saved.iter().map(|name| article(name)).collect();
            assert_eq!(ids.saved, saved);
            listed(&counts).await
        };
        let index_counts = async |db: &EmbeddingsDb| {
            let counts = read_feed_counts(db).await.unwrap();
            assert!(matches!(counts, FeedCounts::Indexed(_)));
            listed(&counts).await
        };

        // A table from before the column existed, and one whose rows are not filled yet.
        db.drop_column("feeds").await;
        let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(file_counts(&old).await, expected);
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(file_counts(&db).await, expected);

        // One article without recorded Feeds is enough to need the files, though it is
        // neither unread nor Saved.
        let ids = |names: &[&str]| names.iter().map(|name| article(name)).collect::<Vec<_>>();
        db.update_feed_members("first", &ids(&["unread", "colored", "tagged"]))
            .await
            .unwrap();
        db.update_feed_members("second", &ids(&["unread", "annotated"]))
            .await
            .unwrap();
        assert_eq!(file_counts(&db).await, expected);

        // An article in Trash without recorded Feeds is not.
        db.update_feed_members("first", &ids(&["unread", "colored", "tagged", "plain"]))
            .await
            .unwrap();
        assert_eq!(index_counts(&db).await, expected);
        db.update_feed_members("second", &ids(&["unread", "annotated", "trashed"]))
            .await
            .unwrap();
        assert_eq!(index_counts(&db).await, expected);

        db.drop_column("is_saved").await;
        let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(index_counts(&old).await, expected);

        let unknown = list_counted_feeds(library, &FeedCounts::Unknown, None)
            .await
            .unwrap();
        assert_eq!(unknown.len(), 3);
        assert!(unknown.iter().all(|feed| feed.count_pending));
        assert!(
            unknown
                .iter()
                .all(|feed| (feed.unread_count, feed.saved_count) == (0, 0))
        );
    }

    /// The list from the index, and the same list from the files alone.
    async fn both_lists(library: &Path, db: &EmbeddingsDb) -> [serde_json::Value; 2] {
        let counts = read_feed_counts(db).await.unwrap();
        assert!(matches!(counts, FeedCounts::Indexed(_)));
        let indexed = list_counted_feeds(library, &counts, None).await.unwrap();
        let ids = FeedStateIds::default();
        let parsed = list_feeds(library, &ids).await.unwrap();
        [&indexed, &parsed].map(|feeds| serde_json::to_value(feeds).unwrap())
    }

    #[tokio::test]
    async fn the_feed_list_parses_only_the_files_that_changed_since_they_were_indexed() {
        use crate::embeddings::EmbeddingEntry;

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        for feed in ["edited", "kept", "removed"] {
            save_feed(library, feed, &["one", "two"]);
        }
        let ids = FeedStateIds::default();
        let title = "Described";
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
            <id>described</id><title>Described</title><subtitle>About it</subtitle>
            <updated>2026-02-01T00:00:00Z</updated>
            <xaga:publisher_updated>true</xaga:publisher_updated>
            <link rel="self" href="https://example.test/described"/></feed>"#;
        std::fs::write(crate::library::feed_path(library, "described"), xml).unwrap();
        let view = Some(ArticleView::Reader);
        let token = WriteToken::for_test;
        update_feed_settings(library, "described", title, view, &ids, token())
            .await
            .unwrap();
        let favorites = library.join("metadata/favorites.yaml");
        std::fs::create_dir_all(favorites.parent().unwrap()).unwrap();
        std::fs::write(favorites, "favorites:\n- type: feed\n  id: kept\n").unwrap();

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let (feeds, _) = discover_feeds(library, None, None, false, None, "Test")
            .await
            .unwrap();
        let rows = feeds
            .iter()
            .map(|feed| EmbeddingEntry::from_feed(feed, None));
        db.create_batch(rows.collect()).await.unwrap();
        let [indexed, parsed] = both_lists(library, &db).await;
        assert_eq!(indexed, parsed);

        // Only the index has this title, so the list shows it while the file is unchanged.
        let mut kept = db.find_entry_by_id("kept").await.unwrap().unwrap();
        kept.title = "From the index".into();
        db.upsert(kept).await.unwrap();
        let titles = |feeds: &serde_json::Value| {
            let feeds = feeds.as_array().unwrap().iter();
            feeds
                .map(|feed| feed["title"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let [indexed, _] = both_lists(library, &db).await;
        let expected = ["Described", "edited", "From the index", "removed"];
        assert_eq!(titles(&indexed), expected);

        // The index has none of these changes yet.
        update_feed_settings(library, "edited", "My name", None, &ids, token())
            .await
            .unwrap();
        delete_feed(library, "removed", token()).await.unwrap();
        save_feed(library, "added", &["three"]);
        let [indexed, _] = both_lists(library, &db).await;
        let expected = ["added", "Described", "My name", "From the index"];
        assert_eq!(titles(&indexed), expected);

        // A table from before the details existed still lists every Feed.
        db.drop_column("feed_details").await;
        let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(library))
            .await
            .unwrap();
        let [indexed, parsed] = both_lists(library, &old).await;
        assert_eq!(indexed, parsed);
    }

    #[tokio::test]
    async fn saving_the_same_feed_again_leaves_its_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        std::fs::create_dir_all(crate::library::feeds_dir(library)).unwrap();
        let mut atom = seed_atom("feed".into(), "https://example.test/feed".into());
        let save = async |atom: &Atom| {
            let saved = write_feed_atom(library, "feed", atom, false, WriteToken::for_test());
            saved.await.unwrap().unwrap()
        };
        // The second write adds the creation time, which a new file does not record.
        save(&atom).await;
        let saved = save(&atom).await;
        let path = crate::library::feed_path(library, "feed");
        assert_eq!(saved.file, Some(FileStamp::read(&path).await.unwrap()));
        assert_eq!(save(&atom).await.file, saved.file);

        crate::atom::set_self_link_url(&mut atom, "https://example.test/moved");
        assert_ne!(save(&atom).await.file, saved.file);
    }

    #[tokio::test]
    async fn an_article_byline_comes_from_the_first_saved_feed_that_holds_it() {
        let library = tempfile::tempdir().unwrap();
        let save = |feed: &str, entries: &str| {
            let path = crate::library::feed_path(library.path(), feed);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!(
                    r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
                    <id>{feed}</id><title>F</title><updated>2026-01-01T00:00:00Z</updated>
                    {entries}</feed>"#
                ),
            )
            .unwrap();
        };
        save(
            "feedaaaaaaaa",
            r#"<entry><id>e</id><title>E</title><link href="https://example.test/e"/>
            <updated>2024-01-01T00:00:00Z</updated>
            <author><name>Jane Doe</name></author></entry>"#,
        );
        let id = crate::util::url_hash12("https://example.test/e");
        assert_eq!(
            read_entry_authors(library.path(), &id, None).await,
            ["Jane Doe"]
        );
        assert!(
            read_entry_authors(library.path(), "000000000000", None)
                .await
                .is_empty()
        );
    }

    #[test]
    fn feed_article_view_comes_from_the_local_atom_extension() {
        let id = "feedid123456";
        let mut atom = seed_atom(id.into(), "https://example.test/feed".into());
        let article_view = |atom: &Atom| atom_to_feed(id, atom, 0, 0, String::new()).article_view;
        assert_eq!(article_view(&atom), None);

        let incoming = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
            <id>urn:example:feed</id><title>Example</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <xaga:article_view>reader</xaga:article_view>
        </feed>"#;
        apply_incoming(&mut atom, parse_incoming_atom(incoming).unwrap(), id);
        assert_eq!(article_view(&atom), None);

        let saved_xml = incoming.replace(">reader<", ">summary<");
        let mut saved = parse_atom(&saved_xml).unwrap();
        apply_incoming(&mut saved, parse_incoming_atom(incoming).unwrap(), id);
        assert_eq!(
            article_view(&saved),
            Some(crate::types::ArticleView::Summary),
        );
    }

    #[tokio::test]
    async fn feed_settings_survive_stale_refreshes_and_clearing_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let id = "feedid123456";
        tokio::fs::create_dir_all(crate::library::feeds_dir(library))
            .await
            .unwrap();
        let atom = seed_atom(id.into(), "https://example.test/feed".into());
        write_feed_atom(library, id, &atom, false, WriteToken::for_test())
            .await
            .unwrap();

        let ids = FeedStateIds::default();
        let bookmarked = HashSet::new();
        let path = crate::library::feed_path(library, id);
        let read = || read_feed(library, id, &ids, &bookmarked);
        for view in [Some(ArticleView::Reader), Some(ArticleView::Summary), None] {
            let stale = parse_atom(&tokio::fs::read_to_string(&path).await.unwrap()).unwrap();
            let updated =
                update_feed_settings(library, id, "Example", view, &ids, WriteToken::for_test())
                    .await
                    .unwrap();
            assert_eq!(updated.article_view, view);
            write_feed_atom(library, id, &stale, true, WriteToken::for_test())
                .await
                .unwrap();
            assert_eq!(read().await.unwrap().article_view, view);
        }
        let saved = tokio::fs::read_to_string(&path).await.unwrap();
        assert!(!saved.contains("article_view"));
    }

    #[tokio::test]
    async fn failed_initial_refresh_reports_the_saved_subscription_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
        let client = reqwest::Client::new();
        // Bind and release a port so that the connection is refused.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let url = &format!("https://127.0.0.1:{port}/feed");
        let ids = FeedStateIds::default();
        let result = add_feed(
            &client,
            dir.path(),
            &writer,
            url,
            &ids,
            &HashSet::new(),
            1,
            1024,
            &async |html| Ok(html),
        )
        .await;
        let Err(FeedError::SavedRefresh { id, .. }) = result else {
            panic!("expected a saved Feed ID after the refresh failed: {result:?}");
        };
        let saved = read_feed(dir.path(), &id, &ids, &HashSet::new())
            .await
            .unwrap();
        assert_eq!(&saved.url, url);
        assert!(
            refresh_saved_feed(
                &client,
                dir.path(),
                &writer,
                &id,
                &ids,
                1,
                1024,
                &async |html| Ok(html)
            )
            .await
            .is_err()
        );
        assert_eq!(list_feeds(dir.path(), &ids).await.unwrap().len(), 1);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn feed_discovery_summarizes_unread_only_for_the_feed_list() {
        use crate::{favorites::FavoriteTarget, fs::WalkOutcome, library};

        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "saved-feed";
        let path = library::feed_path(lib, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
                <id>publisher</id><xaga:id>saved-feed</xaga:id><title>Feed title</title>
                <subtitle>Feed description</subtitle><updated>2026-01-01T00:00:00Z</updated>
                <link rel="self" href="https://example.com/feed"/>
                <entry><id>publisher-entry</id><title>Unread</title>
                    <link href="https://example.com/other" rel="related"/>
                    <link href="http://www.example.com/unread/#fragment" rel="alternate"/>
                </entry>
                <entry><id>other-entry</id><title>Read</title>
                    <link href="https://example.com/read" rel="alternate"/>
                </entry>
            </feed>"#,
        )
        .unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(lib),
            library::acquire_lock(&LibraryLocation::local(lib)).unwrap(),
        );
        writer
            .set_favorite(FavoriteTarget::Feed { id: id.into() }, true)
            .await
            .unwrap();

        let ids = FeedStateIds {
            unread: HashSet::from([url_hash12("https://example.com/unread")]),
            saved: HashSet::from([
                url_hash12("https://example.com/unread"),
                url_hash12("https://example.com/read"),
            ]),
            unknown: false,
        };
        let listed = list_feeds_with_writer(lib, &ids, Some(&writer))
            .await
            .unwrap();
        let (recovered, outcome) =
            discover_feeds(lib, None, None, false, Some(&writer), "Feed recovery")
                .await
                .unwrap();
        assert_eq!(outcome, WalkOutcome::Enumerated);
        let [listed] = listed.as_slice() else {
            panic!("expected one listed feed")
        };
        let [recovered] = recovered.as_slice() else {
            panic!("expected one recovered feed")
        };
        assert_eq!(listed.unread_count, 1);
        assert_eq!(recovered.unread_count, 0);
        assert_eq!(listed.saved_count, 2);
        assert_eq!(recovered.saved_count, 0);
        assert_eq!(listed.entry_count, 2);
        assert_eq!(recovered.id, id);
        assert_eq!(recovered.title, listed.title);
        assert_eq!(recovered.summary, listed.summary);
        assert_eq!(recovered.url, listed.url);
        assert!(listed.is_favorite && recovered.is_favorite);
        writer.shutdown().await;
    }

    #[test]
    fn a_feed_is_saved_when_its_atom_exists_at_the_path_add_feed_uses() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://www.example.com/feed/";

        assert!(!is_saved_feed(dir.path(), url).unwrap());

        let (_, id, path) = feed_location(dir.path(), url).unwrap();
        assert_eq!(id, url_to_feed_id("https://example.com/feed").unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "<feed/>").unwrap();
        assert!(is_saved_feed(dir.path(), url).unwrap());
        assert!(is_saved_feed(dir.path(), "not a url").is_err());
    }

    #[tokio::test]
    async fn a_saved_feed_lists_its_unread_articles_from_the_atom_without_trashed_ones() {
        use crate::library;

        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "saved-feed";
        let path = library::feed_path(lib, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
                <id>publisher</id><xaga:id>saved-feed</xaga:id><title>Feed title</title>
                <updated>2026-01-01T00:00:00Z</updated>
                <link rel="self" href="https://example.com/feed"/>
                <entry><id>one</id><title>First</title><updated>2026-01-02T00:00:00Z</updated>
                    <link href="https://example.com/first" rel="alternate"/>
                </entry>
                <entry><id>two</id><title>In Trash</title><updated>2026-01-03T00:00:00Z</updated>
                    <link href="https://example.com/trashed" rel="alternate"/>
                </entry>
                <entry><id>three</id><title>Second</title><updated>2026-01-04T00:00:00Z</updated>
                    <link href="https://example.com/second" rel="alternate"/>
                </entry>
                <entry><id>four</id><title>First again</title><updated>2026-01-05T00:00:00Z</updated>
                    <link href="https://example.com/first" rel="alternate"/>
                </entry>
            </feed>"#,
        )
        .unwrap();
        for url in ["https://example.com/first", "https://example.com/second"] {
            let entry = library::entry_path(lib, &url_hash12(url));
            std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
            std::fs::write(entry, "---\nsource: x\n---\n").unwrap();
        }

        let rows = list_atom_entries(lib, id, None).await.unwrap();

        assert_eq!(
            rows.iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        assert!(rows.iter().all(|row| row.is_unread && !row.is_favorite));
        assert!(rows.iter().all(|row| row.color.is_none()));
        assert_eq!(rows[0].id, url_hash12("https://example.com/first"));
        assert!(matches!(
            list_atom_entries(lib, "missing-feed", None).await,
            Err(FeedError::NotFound(_))
        ));
    }

    #[test]
    fn fetch_address_preserves_host_and_path_without_changing_identity() {
        let supplied = "https://www.smithsonianmag.com/rss/air-space-magazine/";
        let canonical = "https://smithsonianmag.com/rss/air-space-magazine";
        assert_eq!(fetch_url(supplied).unwrap(), supplied);
        let id = url_to_feed_id(supplied).unwrap();
        assert_eq!(id, url_to_feed_id(canonical).unwrap());
        let mut atom = seed_atom(id, canonical.to_string());
        crate::atom::set_self_link_url(&mut atom, supplied);
        let xml = String::from_utf8(atom_to_xml(&atom).unwrap()).unwrap();
        let stored = parse_atom(&xml).unwrap();
        assert_eq!(self_link_url(&stored).as_deref(), Some(supplied));
        assert_eq!(
            fetch_url(" http://www.example.com/rss/?a=1&b=2#fragment ").unwrap(),
            "https://www.example.com/rss/?a=1&b=2"
        );
    }

    /// Serves one canned HTTP response on a random loopback port and hands
    /// back the request head it received. Plain client, no network proxy — the
    /// proxied client can't be exercised here because the proxy blocks
    /// loopback targets (same constraint as the fetch_client tests).
    fn serve_once(response: Vec<u8>) -> (u16, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buf[..n]),
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&head).to_lowercase());
            let _ = stream.write_all(&response);
        });
        (port, rx)
    }

    fn xml_response(body: &[u8], gzipped: bool) -> Vec<u8> {
        let encoding = if gzipped {
            "Content-Encoding: gzip\r\n"
        } else {
            ""
        };
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
            encoding,
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        response
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(bytes).unwrap();
        enc.finish().unwrap()
    }

    const TINY_XML: &[u8] = b"<feed xmlns=\"http://www.w3.org/2005/Atom\"></feed>";

    /// `gzip(false)` sends no `Accept-Encoding` header at all — the request
    /// shape must stay byte-identical to the pre-gzip-feature client, because
    /// the header's absence is the documented default (see
    /// docs/architecture/security/fetching_untrusted_content.md).
    #[tokio::test]
    async fn gzip_disabled_sends_no_accept_encoding() {
        let (port, rx) = serve_once(xml_response(TINY_XML, false));
        let client = reqwest::Client::builder().gzip(false).build().unwrap();
        fetch_xml(&client, &format!("http://127.0.0.1:{port}/"), 5, 1 << 20)
            .await
            .unwrap();
        let head = rx.recv().unwrap();
        assert!(
            !head.contains("accept-encoding"),
            "expected no Accept-Encoding header, got:\n{head}"
        );
    }

    /// `gzip(true)` negotiates gzip and transparently decompresses.
    #[tokio::test]
    async fn gzip_enabled_sends_accept_encoding_and_decompresses() {
        let (port, rx) = serve_once(xml_response(&gzip(TINY_XML), true));
        let client = reqwest::Client::builder().gzip(true).build().unwrap();
        let body = fetch_xml(&client, &format!("http://127.0.0.1:{port}/"), 5, 1 << 20)
            .await
            .unwrap();
        assert_eq!(body.as_bytes(), TINY_XML);
        let head = rx.recv().unwrap();
        assert!(
            head.contains("accept-encoding: gzip"),
            "expected Accept-Encoding: gzip, got:\n{head}"
        );
    }

    /// The `max_body_bytes` cap counts *decompressed* bytes: reqwest inflates
    /// before `chunk()` yields, so a small compressed response cannot smuggle
    /// an over-limit body past the cap (decompression-bomb bound).
    #[tokio::test]
    async fn gzip_cap_counts_decompressed_bytes() {
        let inflated = vec![b'a'; 64 * 1024];
        let compressed = gzip(&inflated);
        let cap: u64 = 1024;
        assert!(
            (compressed.len() as u64) < cap,
            "test premise: compressed body must fit under the cap"
        );
        let (port, _rx) = serve_once(xml_response(&compressed, true));
        let client = reqwest::Client::builder().gzip(true).build().unwrap();
        let err = fetch_xml(&client, &format!("http://127.0.0.1:{port}/"), 5, cap)
            .await
            .expect_err("over-cap decompressed body must be refused");
        assert!(
            matches!(err, FeedError::BodyTooLarge { max_bytes, .. } if max_bytes == cap),
            "expected BodyTooLarge, got: {err:?}"
        );
    }

    #[tokio::test]
    async fn log_summary_gives_the_failure_without_the_feed() {
        // Bind and release a port so that the connection is refused.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let url = format!("http://127.0.0.1:{port}/private-feed");
        let source = reqwest::Client::new().get(&url).send().await.unwrap_err();
        let error = FeedError::SavedRefresh {
            id: "0123456789ab".into(),
            source: Box::new(FeedError::Http { url, source }),
        };
        assert!(error.to_string().contains("private-feed"));
        assert_eq!(
            error.log_summary(),
            "feed:saved-refresh: feed:http: could not connect"
        );
        assert_eq!(
            FeedError::BodyTooLarge {
                url: "https://example.org/private-feed".into(),
                max_bytes: 5
            }
            .log_summary(),
            "feed:body-too-large: limit 5 bytes"
        );
        assert_eq!(
            FeedError::FeedParse("private content".into()).log_summary(),
            "feed:parse"
        );
    }

    #[tokio::test]
    async fn adding_an_address_that_is_not_a_web_page_saves_no_feed() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        for url in ["file:///private/feed.xml", "javascript:void(0)"] {
            let error = add_feed(
                &reqwest::Client::new(),
                library,
                &writer,
                url,
                &FeedStateIds::default(),
                &HashSet::new(),
                2,
                1 << 20,
                &async |html| Ok(html),
            )
            .await
            .unwrap_err();
            assert!(matches!(error, FeedError::UnsupportedScheme), "{error:?}");
            assert_eq!(error.code(), "feed:invalid-url");
            assert!(!is_saved_feed(library, url).unwrap());
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_refresh_skips_items_that_are_not_web_pages() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <entry><id>1</id><title>Script</title><link href="javascript:void(0)"/>
              <updated>2026-01-01T00:00:00Z</updated></entry>
            <entry><id>2</id><title>Page</title><link href="https://example.org/page"/>
              <updated>2026-01-01T00:00:00Z</updated></entry></feed>"#;
        let (port, _request) = serve_once(xml_response(xml.as_bytes(), false));
        let atom = seed_atom("feed".into(), format!("http://127.0.0.1:{port}/"));
        tokio::fs::create_dir_all(crate::library::feeds_dir(library))
            .await
            .unwrap();
        write_feed_atom(library, "feed", &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        let (_, created) = refresh_saved_feed(
            &reqwest::Client::new(),
            library,
            &writer,
            "feed",
            &FeedStateIds::default(),
            2,
            1 << 20,
            &async |html| Ok(html),
        )
        .await
        .unwrap();
        let urls: Vec<_> = created.iter().map(|entry| entry.url.as_str()).collect();
        assert_eq!(urls, ["https://example.org/page"]);
        let rejected = url_hash12(&normalize_url("javascript:void(0)").unwrap());
        assert!(!crate::library::entry_path(library, &rejected).exists());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn refresh_pass_retains_success_and_identifies_failed_feed() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        tokio::fs::create_dir_all(crate::library::feeds_dir(library))
            .await
            .unwrap();
        let (port, _request) = serve_once(xml_response(TINY_XML, false));
        let client = reqwest::Client::new();
        for (id, title, url) in [
            ("good", "Working feed", format!("http://127.0.0.1:{port}/")),
            ("bad", "Unavailable feed", "https://[invalid".to_owned()),
        ] {
            let mut atom = seed_atom(id.into(), url);
            atom.set_title(title);
            write_feed_atom(library, id, &atom, false, WriteToken::for_test())
                .await
                .unwrap();
        }
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        let results = refresh_all_feeds(
            &client,
            library,
            &writer,
            &FeedStateIds::default(),
            &HashSet::new(),
            2,
            1 << 20,
            &async |html| Ok(html),
        )
        .await;
        assert_eq!(results.len(), 2);
        let success = results.iter().find(|(id, _, _)| id == "good").unwrap();
        let (feed, articles) = success.2.as_ref().unwrap();
        assert_eq!(feed.id, "good");
        assert!(
            articles.is_empty(),
            "no-new-article refresh is still successful"
        );
        // The index records each article's Feeds from these.
        assert_eq!(feed.member_ids.as_deref(), Some(&[][..]));
        assert!(feed.file.known().is_some());

        let failure = results.iter().find(|(id, _, _)| id == "bad").unwrap();
        assert_eq!(failure.1, "Unavailable feed");
        assert!(failure.2.is_err());
        writer.shutdown().await;
    }

    /// Serves each request with the body `respond` returns for its path, all at once.
    async fn serve_feeds<F, R>(respond: F) -> u16
    where
        F: Fn(String) -> R + Send + 'static,
        R: Future<Output = String> + Send + 'static,
    {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(stream.read_u8().await.unwrap());
                }
                let head = String::from_utf8(head).unwrap();
                let path = head.split(' ').nth(1).unwrap().trim_start_matches('/');
                let body = respond(path.to_owned());
                tokio::spawn(async move {
                    let response = xml_response(body.await.as_bytes(), false);
                    let _ = stream.write_all(&response).await;
                });
            }
        });
        port
    }

    /// Saves feeds without articles that are fetched from `port`, and returns their IDs in
    /// the order a refresh reads them.
    async fn save_served_feeds(library: &Path, port: u16, count: usize) -> Vec<String> {
        for i in 0..count {
            let id = format!("feed-{i}");
            save_feed(library, &id, &[]);
            let path = crate::library::feed_path(library, &id);
            let mut atom = parse_atom(&std::fs::read_to_string(&path).unwrap()).unwrap();
            crate::atom::set_self_link_url(&mut atom, &format!("http://127.0.0.1:{port}/{id}"));
            std::fs::write(&path, atom_to_xml(&atom).unwrap()).unwrap();
        }
        let mut ids = Vec::new();
        crate::persistence::walk::for_each_atom_with_writer(
            &crate::library::feeds_dir(library),
            "Test discovery",
            |path, _| ids.push(crate::util::entity_id(&path)),
            None,
        )
        .await;
        ids
    }

    fn served_xml(feed: &str, article: &str) -> String {
        format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{feed}</id><title>{feed}</title>
            <updated>2026-01-02T00:00:00Z</updated>
            <entry><id>{article}</id><title>{article}</title><updated>2026-01-02T00:00:00Z</updated>
                <link rel="alternate" href="https://example.test/{article}"/></entry></feed>"#
        )
    }

    async fn refresh_served(
        library: &Path,
        timeout_secs: u64,
    ) -> Vec<(String, String, Result<(Feed, Vec<Entry>)>)> {
        let lock = crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        let results = refresh_all_feeds(
            &reqwest::Client::new(),
            library,
            &writer,
            &FeedStateIds::default(),
            &HashSet::new(),
            timeout_secs,
            1 << 20,
            &async |html| Ok(html),
        )
        .await;
        writer.shutdown().await;
        results
    }

    #[tokio::test]
    async fn a_refresh_fetches_eight_feeds_at_once_and_no_more() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let dir = tempfile::tempdir().unwrap();
        let (active, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        // No request is answered until eight are waiting, so fewer at once would time out.
        let eight = Arc::new(tokio::sync::Barrier::new(8));
        let port = serve_feeds({
            let peak = peak.clone();
            move |id| {
                let (active, peak, eight) = (active.clone(), peak.clone(), eight.clone());
                async move {
                    peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
                    eight.wait().await;
                    // Leaves time for a ninth request to arrive.
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    active.fetch_sub(1, SeqCst);
                    served_xml(&id, &id)
                }
            }
        })
        .await;
        save_served_feeds(dir.path(), port, 16).await;

        let results = refresh_served(dir.path(), 10).await;

        assert_eq!(results.len(), 16);
        for (id, _, result) in results {
            assert_eq!(result.unwrap().1.len(), 1, "{id}");
        }
        assert_eq!(peak.load(SeqCst), 8);
    }

    #[tokio::test]
    async fn a_stalled_feed_does_not_hold_up_the_others_or_change_their_order() {
        use std::sync::{Arc, Mutex};
        let dir = tempfile::tempdir().unwrap();
        const FEEDS: usize = 20;
        let stalled = Arc::new(Mutex::new(String::new()));
        // Gains a permit for each of the other feeds that is requested.
        let requested = Arc::new(tokio::sync::Semaphore::new(0));
        let port = serve_feeds({
            let stalled = stalled.clone();
            move |id| {
                let is_stalled = *stalled.lock().unwrap() == id;
                let requested = requested.clone();
                async move {
                    if is_stalled {
                        let others = requested.acquire_many(FEEDS as u32 - 1).await;
                        others.unwrap().forget();
                    } else {
                        requested.add_permits(1);
                    }
                    served_xml(&id, &id)
                }
            }
        })
        .await;
        let ids = save_served_feeds(dir.path(), port, FEEDS).await;
        // The first feed read is the last to finish.
        *stalled.lock().unwrap() = ids[0].clone();

        let results = refresh_served(dir.path(), 10).await;

        assert!(results.iter().all(|(_, _, result)| result.is_ok()));
        let refreshed: Vec<_> = results.into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(refreshed, ids);
    }

    #[tokio::test]
    async fn an_article_new_in_two_feeds_at_once_is_created_once_and_listed_in_both() {
        let dir = tempfile::tempdir().unwrap();
        let both = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        let port = serve_feeds(move |id| {
            let both = both.clone();
            async move {
                both.wait().await;
                served_xml(&id, "shared")
            }
        })
        .await;
        save_served_feeds(dir.path(), port, 2).await;

        let results = refresh_served(dir.path(), 10).await;

        let mut created = Vec::new();
        for (_, _, result) in results {
            let (feed, articles) = result.unwrap();
            assert_eq!(feed.member_ids.known().unwrap(), [article("shared")]);
            created.extend(articles);
        }
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].id, article("shared"));
    }

    #[tokio::test]
    async fn refreshing_every_feed_counts_its_new_articles_in_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        save_feed(library, "feed", &["known"]);
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>Feed</title>
            <updated>2026-01-02T00:00:00Z</updated>
            <entry><id>new</id><title>New</title><updated>2026-01-02T00:00:00Z</updated>
                <link rel="alternate" href="https://example.test/new"/></entry></feed>"#;
        let (port, _request) = serve_once(xml_response(xml.as_bytes(), false));
        let path = crate::library::feed_path(library, "feed");
        let mut atom = parse_atom(&std::fs::read_to_string(&path).unwrap()).unwrap();
        crate::atom::set_self_link_url(&mut atom, &format!("http://127.0.0.1:{port}/"));
        std::fs::write(&path, atom_to_xml(&atom).unwrap()).unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);

        let mut results = refresh_all_feeds(
            &reqwest::Client::new(),
            library,
            &writer,
            &FeedStateIds::default(),
            &HashSet::new(),
            2,
            1 << 20,
            &async |html| Ok(html),
        )
        .await;
        let (mut feed, created) = results.remove(0).2.unwrap();
        writer.shutdown().await;
        assert_eq!(created.len(), 1);
        let mut members = std::mem::take(&mut feed.member_ids).known().unwrap();
        members.sort();
        let mut expected = ["known", "new"].map(article);
        expected.sort();
        assert_eq!(members, expected);

        // The app writes the new article's row, then records the Feed's articles.
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut row = index_row(created[0].id.clone(), crate::types::Kind::Entry);
        row.is_unread = true;
        db.create_batch(vec![row]).await.unwrap();
        db.update_feed_members(&feed.id, &members).await.unwrap();
        let counts = db.count_feeds().await.unwrap().unwrap();
        assert_eq!(counts["feed"].unread, 1);
    }

    #[tokio::test]
    async fn feed_dates_preserve_creation_time_and_track_the_publisher() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let id = "feed";
        let path = crate::library::feed_path(library, id);
        let ids = FeedStateIds::default();
        let mut atom = seed_atom(id.into(), "https://example.org/feed".into());
        write_feed_atom(library, id, &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        let initial_creation = file_created_at(&path).unwrap();

        let rss = r#"<rss version="2.0"><channel><title>Feed</title>
            <link>https://example.org/</link><description>Example feed</description>
            <pubDate>Thu, 01 Jan 2026 00:00:00 GMT</pubDate>
            <lastBuildDate>Fri, 02 Jan 2026 00:00:00 GMT</lastBuildDate>
            </channel></rss>"#;
        apply_incoming(&mut atom, parse_incoming_atom(rss).unwrap(), id);
        write_feed_atom(library, id, &atom, true, WriteToken::for_test())
            .await
            .unwrap();

        let saved = parse_atom(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(feed_created_at(&saved), Some(initial_creation.as_str()));
        let feed = update_feed_settings(library, id, "Renamed", None, &ids, WriteToken::for_test())
            .await
            .unwrap();
        assert_eq!(feed.created_at, initial_creation);
        assert_eq!(
            feed.updated_at.as_deref(),
            Some("2026-01-01T00:00:00+00:00")
        );

        let atom_xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <id>publisher</id><title>Feed</title><updated>2026-03-01T12:00:00Z</updated>
            </feed>"#;
        apply_incoming(&mut atom, parse_incoming_atom(atom_xml).unwrap(), id);
        assert_eq!(
            atom_to_feed(id, &atom, 0, 0, initial_creation.clone())
                .updated_at
                .as_deref(),
            Some("2026-03-01T12:00:00+00:00")
        );

        let rss_without_pub_date =
            rss.replace("<pubDate>Thu, 01 Jan 2026 00:00:00 GMT</pubDate>", "");
        apply_incoming(
            &mut atom,
            parse_incoming_atom(&rss_without_pub_date).unwrap(),
            id,
        );
        assert_eq!(
            atom_to_feed(id, &atom, 0, 0, initial_creation).updated_at,
            None
        );
    }

    /// An RSS item's Entry file records the item's publication time and no update
    /// time: the channel's build date is not a statement about the item.
    #[tokio::test]
    async fn refresh_saves_the_publisher_dates_of_each_entry() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let id = "feed";
        tokio::fs::create_dir_all(crate::library::feeds_dir(library))
            .await
            .unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);

        let rss = r#"<rss version="2.0"><channel><title>Feed</title>
            <link>https://example.test/</link><description>Example</description>
            <lastBuildDate>Sat, 12 Dec 2026 18:30:00 GMT</lastBuildDate>
            <item><guid>a</guid><title>First</title><link>https://example.test/a</link>
              <pubDate>Mon, 01 Jan 2024 10:00:00 GMT</pubDate></item>
            </channel></rss>"#;
        let mut atom = seed_atom(id.into(), "https://example.test/feed".into());
        let added = apply_incoming(&mut atom, parse_incoming_atom(rss).unwrap(), id);
        commit_via_writer(&writer, id, &atom, added, false)
            .await
            .unwrap();

        let entry_file =
            crate::library::entry_path(library, &crate::util::url_hash12("https://example.test/a"));
        let saved = tokio::fs::read_to_string(entry_file).await.unwrap();
        let has_field = |name: &str| saved.lines().any(|line| line.starts_with(name));
        assert!(has_field("published:"), "{saved}");
        assert!(has_field("created:"), "{saved}");
        assert!(!has_field("updated:"), "{saved}");

        let rows = list_atom_entries(library, id, None).await.unwrap();
        let row = rows.iter().find(|row| row.title == "First").unwrap();
        assert_eq!(
            crate::types::ManagedEntity::effective_at(row)
                .unwrap()
                .to_rfc3339(),
            "2024-01-01T10:00:00+00:00"
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn refresh_reports_every_article_the_saved_feed_lists() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        tokio::fs::create_dir_all(crate::library::feeds_dir(library))
            .await
            .unwrap();
        let rss = br#"<rss version="2.0"><channel><title>Feed</title>
            <link>https://example.test/</link><description>Example</description>
            <item><guid>a</guid><title>First</title><link>https://example.test/a</link></item>
            </channel></rss>"#;
        let (port, _request) = serve_once(xml_response(rss, false));
        let mut atom = seed_atom("feed".into(), format!("http://127.0.0.1:{port}/"));
        let earlier = r#"<rss version="2.0"><channel><title>Feed</title>
            <link>https://example.test/</link><description>Example</description>
            <item><guid>b</guid><title>Earlier</title><link>https://example.test/b</link></item>
            </channel></rss>"#;
        apply_incoming(&mut atom, parse_incoming_atom(earlier).unwrap(), "feed");
        write_feed_atom(library, "feed", &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );

        let (feed, created) = refresh_saved_feed(
            &reqwest::Client::new(),
            library,
            &writer,
            "feed",
            &FeedStateIds::default(),
            2,
            1 << 20,
            &async |html| Ok(html),
        )
        .await
        .unwrap();
        assert_eq!(created.len(), 1);
        let mut members = feed.member_ids.known().unwrap();
        members.sort();
        let mut expected = ["https://example.test/a", "https://example.test/b"]
            .map(crate::util::url_hash12)
            .to_vec();
        expected.sort();
        assert_eq!(members, expected);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_refresh_updates_an_existing_feeds_description_and_a_failed_one_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let id = "feed";
        let ids = FeedStateIds::default();
        let atom = seed_atom(id.into(), "https://example.test/feed".into());
        write_feed_atom(library, id, &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        let view = Some(ArticleView::Reader);
        let original =
            update_feed_settings(library, id, "My name", view, &ids, WriteToken::for_test())
                .await
                .unwrap();
        assert_eq!(original.summary, None);
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );

        let described = |description: &str| {
            format!(
                "<rss version=\"2.0\"><channel><title>Publisher</title>\
                <link>https://example.test/</link>{description}</channel></rss>"
            )
        };
        for (body, succeeds, expected) in [
            (
                described("<description>&lt;b&gt;Field&lt;/b&gt; notes</description>"),
                true,
                Some("Field notes"),
            ),
            ("not a feed".into(), false, Some("Field notes")),
            (described(""), true, None),
        ] {
            let (port, _request) = serve_once(xml_response(body.as_bytes(), false));
            let result = refresh_feed(
                &reqwest::Client::new(),
                library,
                &writer,
                id,
                Some(&format!("http://127.0.0.1:{port}/")),
                &ids,
                2,
                1 << 20,
                &async |html| Ok(html),
            )
            .await;
            assert_eq!(result.is_ok(), succeeds, "{result:?}");
            let saved = read_feed(library, id, &ids, &HashSet::new()).await.unwrap();
            assert_eq!(saved.summary.as_deref(), expected);
            assert_eq!(saved.title, "My name");
            assert_eq!(saved.article_view, view);
            assert_eq!(saved.created_at, original.created_at);
        }
        writer.shutdown().await;
    }

    /// A refresh commit (`require_exists = true`) must NOT recreate a feed the user removed
    /// during the network fetch; an add commit (`require_exists = false`) creates it. This
    /// is the existence gate that closes the remove-during-refresh resurrection.
    #[tokio::test]
    async fn refresh_commit_does_not_resurrect_a_deleted_feed() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "feedid123456";
        tokio::fs::create_dir_all(crate::library::feeds_dir(lib))
            .await
            .unwrap();
        let atom = feed_to_atom(&Feed {
            article_view: None,
            id: id.into(),
            url: "https://example.com/feed".into(),
            title: "T".into(),
            created_at: String::new(),
            updated_at: None,
            summary: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
            member_ids: Default::default(),
            file: Default::default(),
        });
        let path = crate::library::feed_path(lib, id);

        // Add creates it.
        write_feed_atom(lib, id, &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        assert!(tokio::fs::try_exists(&path).await.unwrap());

        // User removes it (as if during a refresh's fetch).
        tokio::fs::remove_file(&path).await.unwrap();

        // Refresh commit must skip — no resurrection.
        write_feed_atom(lib, id, &atom, true, WriteToken::for_test())
            .await
            .unwrap();
        assert!(
            !tokio::fs::try_exists(&path).await.unwrap(),
            "refresh must not resurrect a deleted feed"
        );

        // Sanity: an add commit still would.
        write_feed_atom(lib, id, &atom, false, WriteToken::for_test())
            .await
            .unwrap();
        assert!(tokio::fs::try_exists(&path).await.unwrap());
    }
}

// A projection error cannot roll back a committed Feed or its created Articles.
async fn project_saved_feed(library_dir: &Path, feed: Feed) -> Feed {
    match project_favorite(library_dir, feed.clone()).await {
        Ok(projected) => projected,
        Err(error) => {
            log::warn!("Couldn't project a Feed's favorite state: {}", error.code());
            feed
        }
    }
}

async fn project_favorite(library_dir: &Path, mut feed: Feed) -> Result<Feed> {
    feed.is_favorite = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::favorites::FavoriteTarget::Feed {
            id: feed.id.clone(),
        });
    Ok(feed)
}
