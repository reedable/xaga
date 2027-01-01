use std::{
    collections::HashSet,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use chrono::{DateTime, SubsecRound, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{HistoryPeriod, LibraryManifest, MAX_RECORD_BYTES, ensure_parents, history_dir};
use crate::{persistence::entries::is_safe_id, types::ArticleView};

/// Identities sufficient to reopen an eligible route from saved local content.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", from = "SavedRoute")]
pub struct HistoryDestination {
    entry_id: Option<String>,
    annotation_id: Option<String>,
    opening_feed_id: Option<String>,
    /// The open Collection.
    collection_id: Option<String>,
    /// Qualifies `collection_id`, or `entry_id` without one: the one in Favorites.
    is_favorite: Option<bool>,
    /// Several Tags browsed together.
    tag_ids: Option<Vec<String>>,
    /// Absent in records saved before 0.31; readers use the current default.
    article_view: Option<ArticleView>,
    opened_from_history: bool,
}

/// A record as any version saved it. Before 0.34 each sort of Collection had its own field.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SavedRoute {
    entry_id: Option<String>,
    annotation_id: Option<String>,
    opening_feed_id: Option<String>,
    collection_id: Option<String>,
    is_favorite: Option<bool>,
    tag_ids: Option<Vec<String>>,
    article_view: Option<ArticleView>,
    opened_from_history: bool,
    article_scope_id: Option<String>,
    feed_id: Option<String>,
    topic_id: Option<String>,
    site_hostname: Option<String>,
    shortcut_id: Option<String>,
    history_period: Option<HistoryPeriod>,
}

impl From<SavedRoute> for HistoryDestination {
    fn from(saved: SavedRoute) -> Self {
        let mut tag_ids = saved.tag_ids;
        let one_tag = tag_ids
            .take_if(|ids| ids.len() == 1)
            .and_then(|mut ids| ids.pop());
        // An article opened from Favorites had itself as its scope.
        let favorite_article =
            saved.article_scope_id.is_some() && saved.article_scope_id == saved.entry_id;
        // The order in which earlier versions looked for the open Collection.
        let collection_id = saved
            .collection_id
            .or_else(|| {
                saved
                    .history_period
                    .map(|period| format!("history:{}", period.id()))
            })
            .or(one_tag)
            .or_else(|| {
                if saved.article_scope_id.is_some() || tag_ids.is_some() {
                    return None;
                }
                saved
                    .feed_id
                    .or(saved.topic_id)
                    .or(saved.site_hostname)
                    .or(saved.shortcut_id)
            });
        Self {
            is_favorite: saved
                .is_favorite
                .or((favorite_article && collection_id.is_none()).then_some(true)),
            entry_id: saved.entry_id,
            annotation_id: saved.annotation_id,
            opening_feed_id: saved.opening_feed_id,
            collection_id,
            tag_ids,
            article_view: saved.article_view,
            opened_from_history: saved.opened_from_history,
        }
    }
}

impl HistoryDestination {
    fn validate(&self) -> io::Result<()> {
        let valid = |id: &str| id != "." && is_safe_id(id);
        if [
            &self.entry_id,
            &self.annotation_id,
            &self.opening_feed_id,
            &self.collection_id,
        ]
        .into_iter()
        .flatten()
        .any(|id| !valid(id))
            || self.tag_ids.iter().flatten().any(|id| !valid(id))
            || (self.annotation_id.is_some() && self.entry_id.is_none())
            || (self.entry_id.is_none() && self.tag_ids.is_none() && self.collection_id.is_none())
        {
            return Err(io::Error::from(ErrorKind::InvalidData));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NavigationPosition {
    /// @minimum 0
    /// @format int
    current: u64,
    /// @minimum 0
    /// @format int
    last: u64,
}

/// The result of an edit to Back/Forward history.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NavigationResult {
    #[serde(flatten)]
    position: NavigationPosition,
    /// The visit this edit recorded.
    #[cfg_attr(feature = "typescript", ts(as = "Option<String>"))]
    visited_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PendingWrite {
    position: NavigationPosition,
    truncate: bool,
    visit_at: Option<DateTime<Utc>>,
    destination: HistoryDestination,
}

#[derive(Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(rename = "SavedHistoryDestination"))]
#[serde(rename_all = "camelCase")]
pub struct SavedDestination {
    /// @minimum 1
    /// @format int
    index: u64,
    route: HistoryDestination,
    url: Option<String>,
}

#[cfg(feature = "typescript")]
impl NavigationResult {
    /// Results with and without a recorded visit, for the generated UI samples.
    pub fn samples() -> Vec<Self> {
        let position = NavigationPosition {
            current: 1,
            last: 2,
        };
        [None, Some(DateTime::UNIX_EPOCH)]
            .map(|visited_at| Self {
                position,
                visited_at,
            })
            .into()
    }
}

#[cfg(feature = "typescript")]
impl SavedDestination {
    /// A destination with every field and one with only the required fields, for the
    /// generated UI samples.
    pub fn samples() -> Vec<Self> {
        let text = || Some("id".to_string());
        let full = HistoryDestination {
            entry_id: text(),
            annotation_id: text(),
            opening_feed_id: text(),
            collection_id: text(),
            is_favorite: Some(true),
            tag_ids: Some(vec!["id".into()]),
            article_view: Some(ArticleView::Reader),
            opened_from_history: true,
        };
        let minimal = HistoryDestination {
            entry_id: text(),
            annotation_id: None,
            opening_feed_id: None,
            collection_id: None,
            is_favorite: None,
            tag_ids: None,
            article_view: None,
            opened_from_history: false,
        };
        vec![
            Self {
                index: 2,
                route: full,
                url: Some("https://example.com/".into()),
            },
            Self {
                index: 1,
                route: minimal,
                url: None,
            },
        ]
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum NavigationEdit {
    Save {
        destination: HistoryDestination,
        replace: bool,
        #[serde(rename = "recordVisit", default)]
        record_visit: bool,
    },
    Move {
        index: u64,
    },
}

pub(crate) fn edit(
    library: &Path,
    edit: NavigationEdit,
    token: crate::library_writer::WriteToken,
) -> Result<Option<NavigationResult>, crate::library_writer::WriterError> {
    use crate::persistence::entries::EntryError;
    if !LibraryManifest::read(library)?.is_some_and(|manifest| manifest.reading_history()) {
        return Ok(None);
    }
    let result = match edit {
        NavigationEdit::Save {
            destination,
            replace,
            record_visit,
        } => {
            destination.validate().map_err(EntryError::from)?;
            if let Some(entry_id) = &destination.entry_id
                && super::super::resolve_entry_path_sync(library, entry_id)
                    .map_err(EntryError::from)?
                    .is_none()
                && super::super::resolve_entry_path_sync(
                    &super::super::trash_dir(library),
                    entry_id,
                )
                .map_err(EntryError::from)?
                .is_none()
            {
                return Ok(None);
            }
            save_destination(library, destination, replace, record_visit, token)
        }
        NavigationEdit::Move { index } => {
            set_cursor(library, index, token).map(|position| NavigationResult {
                position,
                visited_at: None,
            })
        }
    };
    Ok(Some(result.map_err(EntryError::from)?))
}

fn navigation_dir(library: &Path) -> PathBuf {
    history_dir(library).join("navigation")
}

fn destination_path(dir: &Path, index: u64) -> PathBuf {
    dir.join(format!("{index}.route"))
}

fn read<T: DeserializeOwned>(library: &Path, path: &Path) -> io::Result<Option<T>> {
    let Some(data) = super::read_record(library, path)? else {
        return Ok(None);
    };
    serde_json::from_slice(&data)
        .map(Some)
        .map_err(|_| io::Error::from(ErrorKind::InvalidData))
}

fn save<T: Serialize>(library: &Path, path: &Path, value: &T) -> io::Result<()> {
    let data = serde_json::to_vec(value).map_err(|_| io::Error::from(ErrorKind::InvalidData))?;
    if data.len() as u64 > MAX_RECORD_BYTES {
        return Err(io::Error::from(ErrorKind::InvalidData));
    }
    ensure_parents(library, path)?;
    crate::fs::write_atomic(path, &data)
}

pub fn read_position(library: &Path) -> io::Result<NavigationPosition> {
    let dir = navigation_dir(library);
    let position = read::<PendingWrite>(library, &dir.join("pending.json"))?
        .map(|pending| pending.position)
        .or(read(library, &dir.join("position.json"))?)
        .unwrap_or_default();
    if position.current > position.last || position.last > 9_007_199_254_740_991 {
        return Err(io::Error::from(ErrorKind::InvalidData));
    }
    Ok(position)
}

fn read_route(library: &Path, index: u64) -> io::Result<Option<HistoryDestination>> {
    let dir = navigation_dir(library);
    let pending: Option<PendingWrite> = read(library, &dir.join("pending.json"))?;
    let route = if let Some(pending) = pending.filter(|pending| pending.position.current == index) {
        Some(pending.destination)
    } else {
        read(library, &destination_path(&dir, index))?
    };
    if let Some(route) = &route {
        route.validate()?;
    }
    Ok(route)
}

pub(in crate::library) fn finish_pending(library: &Path) -> io::Result<()> {
    let dir = navigation_dir(library);
    let journal = dir.join("pending.json");
    let Some(pending) = read::<PendingWrite>(library, &journal)? else {
        return Ok(());
    };
    pending.destination.validate()?;
    if let (Some(entry_id), Some(visited_at)) = (&pending.destination.entry_id, pending.visit_at) {
        super::append_visit(
            library,
            entry_id,
            visited_at,
            pending.destination.article_view,
            None,
        )?;
    }
    save(
        library,
        &destination_path(&dir, pending.position.current),
        &pending.destination,
    )?;
    save(library, &dir.join("position.json"), &pending.position)?;
    if pending.truncate
        && let Some(records) = super::read_dir(library, &dir)?
    {
        for record in records {
            let record = record?;
            if route_index(&record).is_some_and(|index| index > pending.position.last) {
                crate::fs::remove_file(record.path())?;
            }
        }
    }
    crate::fs::remove_file(journal)?;
    crate::fs::sync_dir(dir)
}

fn save_destination(
    library: &Path,
    destination: HistoryDestination,
    replace: bool,
    record_visit: bool,
    _token: crate::library_writer::WriteToken,
) -> io::Result<NavigationResult> {
    destination.validate()?;
    finish_pending(library)?;
    let previous = read_position(library)?;
    let index = if replace && previous.current > 0 {
        previous.current
    } else {
        previous
            .current
            .checked_add(1)
            .ok_or_else(|| io::Error::from(ErrorKind::InvalidData))?
    };
    let position = NavigationPosition {
        current: index,
        last: if replace {
            index.max(previous.last)
        } else {
            index
        },
    };
    // Opening an article from History, or switching its view there, records no visit.
    let visited_at =
        (record_visit && destination.entry_id.is_some() && !destination.opened_from_history)
            .then(|| Utc::now().trunc_subsecs(6));
    let pending = PendingWrite {
        position,
        truncate: position.last < previous.last,
        visit_at: visited_at,
        destination,
    };
    save(
        library,
        &navigation_dir(library).join("pending.json"),
        &pending,
    )?;
    finish_pending(library)?;
    Ok(NavigationResult {
        position,
        visited_at,
    })
}

fn set_cursor(
    library: &Path,
    index: u64,
    _token: crate::library_writer::WriteToken,
) -> io::Result<NavigationPosition> {
    finish_pending(library)?;
    let mut position = read_position(library)?;
    if index == 0 || index > position.last || read_route(library, index)?.is_none() {
        return Err(io::Error::from(ErrorKind::NotFound));
    }
    position.current = index;
    save(
        library,
        &navigation_dir(library).join("position.json"),
        &position,
    )?;
    Ok(position)
}

/// Find a traversable destination on either side of the session cursor.
pub async fn find_destination(
    library: &Path,
    cursor: u64,
    forward: bool,
) -> Result<Option<SavedDestination>, crate::persistence::entries::EntryError> {
    use crate::persistence::entries::{EntryError, read_entry_metadata};
    let position = read_position(library)?;
    let indexing = LibraryManifest::read(library)
        .map_err(io::Error::other)?
        .is_none_or(|manifest| manifest.document_indexing());
    let mut index = cursor.min(position.last);
    loop {
        let next = if forward {
            index.checked_add(1).filter(|next| *next <= position.last)
        } else {
            index.checked_sub(1).filter(|next| *next > 0)
        };
        let Some(next) = next else { return Ok(None) };
        index = next;
        let Some(mut route) = read_route(library, index)? else {
            let directory = library.to_owned();
            let resume = tokio::task::spawn_blocking(move || {
                nearest_route(&directory, index, position.last, forward)
            })
            .await
            .map_err(io::Error::other)??;
            let Some(resume) = resume else {
                return Ok(None);
            };
            index = if forward { resume - 1 } else { resume + 1 };
            continue;
        };
        let url = if let Some(id) = &route.entry_id {
            match read_entry_metadata(library, id).await {
                Ok(entry) => {
                    if let Some(annotation) = &route.annotation_id {
                        let article =
                            crate::persistence::articles::read_article(library, id).await?;
                        if !article
                            .annotations
                            .iter()
                            .any(|value| &value.id == annotation)
                        {
                            continue;
                        }
                    }
                    Some(entry.url)
                }
                Err(EntryError::NotFound | EntryError::InTrash) => continue,
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        if let Some(id) = &route.opening_feed_id
            && !crate::fs::is_file(crate::library::feed_path(library, id))
        {
            route.opening_feed_id = None;
        }
        // The UI resolves the Collection, and lists All Items when it is gone.
        if !indexing {
            if route.entry_id.is_none() {
                continue;
            }
            route.tag_ids = None;
        }
        return Ok(Some(SavedDestination { index, route, url }));
    }
}

fn nearest_route(library: &Path, from: u64, last: u64, forward: bool) -> io::Result<Option<u64>> {
    let Some(records) = super::read_dir(library, &navigation_dir(library))? else {
        return Ok(None);
    };
    let mut closest = None;
    for record in records {
        let record = record?;
        let Some(index) = route_index(&record).filter(|index| *index > 0 && *index <= last) else {
            continue;
        };
        if index == from || (index > from) != forward {
            continue;
        }
        closest = Some(closest.map_or(index, |current: u64| {
            if forward {
                current.min(index)
            } else {
                current.max(index)
            }
        }));
    }
    Ok(closest)
}

fn route_index(record: &std::fs::DirEntry) -> Option<u64> {
    record
        .file_name()
        .to_str()?
        .strip_suffix(".route")?
        .parse()
        .ok()
}

pub(super) fn has_destinations(library: &Path) -> io::Result<bool> {
    let last = read_position(library)?.last;
    let Some(records) = super::read_dir(library, &navigation_dir(library))? else {
        return Ok(false);
    };
    for record in records {
        if route_index(&record?).is_some_and(|index| index > 0 && index <= last) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn remove_entries(library: &Path, entry_ids: &HashSet<String>) -> io::Result<()> {
    let dir = navigation_dir(library);
    if let Some(records) = super::read_dir(library, &dir)? {
        for record in records {
            let record = record?;
            if record
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("route")
            {
                continue;
            }
            let path = record.path();
            if read::<HistoryDestination>(library, &path)?
                .and_then(|route| route.entry_id)
                .is_some_and(|id| entry_ids.contains(&id))
            {
                crate::fs::remove_file(path)?;
            }
        }
        crate::fs::sync_dir(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{library, library_writer::LibraryWriter};

    fn selected_tag(tag: &str) -> HistoryDestination {
        serde_json::from_value(serde_json::json!({
            "collectionId": tag, "openedFromHistory": false,
        }))
        .unwrap()
    }

    #[test]
    fn writable_startup_finishes_an_interrupted_navigation_write() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let version = library::LibraryVersion::new(0, 24);
        let lock = library::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        let journal = navigation_dir(library).join("pending.json");
        let pending = PendingWrite {
            position: NavigationPosition {
                current: 1,
                last: 1,
            },
            truncate: false,
            visit_at: None,
            destination: selected_tag("A"),
        };
        save(library, &journal, &pending).unwrap();
        drop(lock);
        let _lock = library::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        assert!(!journal.exists());
        assert_eq!(read_position(library).unwrap().current, 1);
        assert_eq!(
            read_route(library, 1)
                .unwrap()
                .unwrap()
                .collection_id
                .unwrap(),
            "A"
        );
    }

    #[test]
    fn article_view_round_trips_and_older_records_have_none() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let _lock = library::open(
            &LibraryLocation::local(library),
            library::LibraryVersion::new(0, 31),
        )
        .unwrap()
        .unwrap();
        let path = destination_path(&navigation_dir(library), 1);
        let mut record = serde_json::json!({
            "entryId": "0123456789ab", "openedFromHistory": false,
        });
        save(library, &path, &record).unwrap();
        assert_eq!(read_route(library, 1).unwrap().unwrap().article_view, None);

        record["articleView"] = "reader".into();
        let route: HistoryDestination = serde_json::from_value(record).unwrap();
        save(library, &path, &route).unwrap();
        assert_eq!(
            read_route(library, 1).unwrap().unwrap().article_view,
            Some(ArticleView::Reader)
        );
    }

    #[test]
    fn records_saved_before_collection_id_open_the_same_collection() {
        let entry = "0123456789ab";
        let cases = [
            (serde_json::json!({"feedId": "feed"}), Some("feed"), None),
            (serde_json::json!({"topicId": "topic"}), Some("topic"), None),
            (
                serde_json::json!({"siteHostname": "example.com"}),
                Some("example.com"),
                None,
            ),
            (
                serde_json::json!({"shortcutId": "__TRASH__", "feedId": null}),
                Some("__TRASH__"),
                None,
            ),
            (
                serde_json::json!({"historyPeriod": {"type": "lastSevenDays"}}),
                Some("history:lastSevenDays"),
                None,
            ),
            (
                serde_json::json!({"historyPeriod": {"type": "year", "year": 2025}}),
                Some("history:2025"),
                None,
            ),
            (serde_json::json!({"tagIds": ["tag"]}), Some("tag"), None),
            (serde_json::json!({"tagIds": ["a", "b"]}), None, None),
            // The article itself was opened from Favorites.
            (
                serde_json::json!({"articleScopeId": entry}),
                None,
                Some(true),
            ),
            // Another article was opened while a favorite article was listed.
            (serde_json::json!({"articleScopeId": "other"}), None, None),
        ];
        for (mut record, collection_id, is_favorite) in cases {
            record["entryId"] = entry.into();
            record["openedFromHistory"] = false.into();
            let route: HistoryDestination = serde_json::from_value(record.clone()).unwrap();
            route.validate().unwrap();
            assert_eq!(route.collection_id.as_deref(), collection_id, "{record}");
            assert_eq!(route.is_favorite, is_favorite, "{record}");
            assert_eq!(
                route.tag_ids.is_some(),
                record["tagIds"].as_array().is_some_and(|ids| ids.len() > 1)
            );

            let saved = serde_json::to_value(&route).unwrap();
            for old in [
                "feedId",
                "topicId",
                "siteHostname",
                "shortcutId",
                "historyPeriod",
                "articleScopeId",
            ] {
                assert!(saved.get(old).is_none(), "{old} is still written");
            }
            let again: HistoryDestination = serde_json::from_value(saved).unwrap();
            assert_eq!(again.collection_id.as_deref(), collection_id);
            assert_eq!(again.is_favorite, is_favorite);
        }
        assert!(
            serde_json::from_value::<HistoryDestination>(serde_json::json!({
                "entryId": entry, "openedFromHistory": false, "unknown": true,
            }))
            .is_err()
        );
    }

    #[tokio::test]
    async fn resumes_from_the_saved_cursor_and_branches_only_on_a_committed_destination() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let version = library::LibraryVersion::new(0, 24);
        let lock = library::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        writer.set_reading_history(version, true).await.unwrap();
        for tag in ["A", "B", "C"] {
            writer
                .edit_history_navigation(NavigationEdit::Save {
                    destination: selected_tag(tag),
                    replace: false,
                    record_visit: false,
                })
                .await
                .unwrap();
        }
        writer
            .edit_history_navigation(NavigationEdit::Move { index: 2 })
            .await
            .unwrap();
        writer.shutdown().await;
        let lock = library::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        let saved = read_position(library).unwrap();
        let back = find_destination(library, saved.current, false)
            .await
            .unwrap()
            .unwrap();
        let forward = find_destination(library, saved.current, true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back.route.collection_id.unwrap(), "A");
        assert_eq!(forward.route.collection_id.unwrap(), "C");
        writer
            .edit_history_navigation(NavigationEdit::Save {
                destination: selected_tag("D"),
                replace: false,
                record_visit: false,
            })
            .await
            .unwrap();
        let d = find_destination(library, 2, true).await.unwrap().unwrap();
        assert_eq!(d.route.collection_id.unwrap(), "D");
        writer.clear_reading_history().await.unwrap();
        assert_eq!(read_position(library).unwrap().current, 0);
        assert!(
            crate::library::LibraryManifest::read(library)
                .unwrap()
                .unwrap()
                .reading_history()
        );
        writer.shutdown().await;
    }
}
