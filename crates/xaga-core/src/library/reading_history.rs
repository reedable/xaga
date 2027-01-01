//! Reading History: what was opened, when, and in which view. The library writer owns
//! changes to its files.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::ReadDir,
    io::{self, ErrorKind, Read},
    ops::Range,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, SubsecRound, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use super::{
    LibraryManifest, METADATA_SUBDIR,
    trash::{check_parents, ensure_parents},
};
use crate::{
    library_writer::WriteToken,
    persistence::entries::is_safe_id,
    query::filter::matches_filter,
    types::{ArticleView, EntityFilter},
};

pub mod navigation;
mod visits;
pub(super) use navigation::finish_pending as finish_navigation;
pub(super) use visits::convert_visit_files;
use visits::{ArticleId, Visit};

const MAX_RECORD_BYTES: u64 = 64 * 1024;

/// When a visit was recorded, to the microsecond.
pub type VisitTime = DateTime<Utc>;

/// An article in a History Collection, with the visit that places it there.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VisitedEntry {
    #[cfg_attr(
        feature = "typescript",
        ts(as = "crate::domain::EntryPayload<'static>")
    )]
    pub entry: crate::types::Entry,
    #[cfg_attr(feature = "typescript", ts(as = "String"))]
    pub visited_at: VisitTime,
    /// `None`: the visit has no recorded view, so the article opens in its default.
    pub article_view: Option<ArticleView>,
}

/// Time-based Collections supported by Reading History.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum HistoryPeriod {
    Today,
    LastSevenDays,
    LastThirtyDays,
    YearToDate,
    Year { year: i32 },
}

impl HistoryPeriod {
    /// The ID that `favorites.yaml` and the UI use for the period.
    fn id(self) -> String {
        match self {
            Self::Today => "today".into(),
            Self::LastSevenDays => "lastSevenDays".into(),
            Self::LastThirtyDays => "lastThirtyDays".into(),
            Self::YearToDate => "yearToDate".into(),
            Self::Year { year } => year.to_string(),
        }
    }

    /// The period that [`Self::id`] names.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        [
            Self::Today,
            Self::LastSevenDays,
            Self::LastThirtyDays,
            Self::YearToDate,
        ]
        .into_iter()
        .find(|period| period.id() == id)
        .or_else(|| id.parse().ok().map(|year| Self::Year { year }))
    }

    fn bounds(self, now: DateTime<Utc>, zone: &impl TimeZone) -> Option<Range<DateTime<Utc>>> {
        use crate::util::local_day_start;
        let today = now.with_timezone(zone).date_naive();
        let through_now = DateTime::from_timestamp_micros(now.timestamp_micros().checked_add(1)?)?;
        Some(match self {
            Self::Today => local_day_start(today, zone)?..through_now,
            Self::LastSevenDays => now.checked_sub_signed(Duration::days(7))?..through_now,
            Self::LastThirtyDays => now.checked_sub_signed(Duration::days(30))?..through_now,
            Self::YearToDate => {
                local_day_start(NaiveDate::from_ymd_opt(today.year(), 1, 1)?, zone)?..through_now
            }
            Self::Year { year } if year < today.year() => {
                let first = NaiveDate::from_ymd_opt(year, 1, 1)?;
                let after_last = NaiveDate::from_ymd_opt(year.checked_add(1)?, 1, 1)?;
                local_day_start(first, zone)?..local_day_start(after_last, zone)?
            }
            Self::Year { .. } => return None,
        })
    }

    fn local_bounds(self, now: DateTime<Utc>) -> Option<Range<DateTime<Utc>>> {
        self.bounds(now, &Local)
    }
}

fn history_dir(library: &Path) -> PathBuf {
    library.join(METADATA_SUBDIR).join("reading-history")
}

fn retired_dir(library: &Path) -> PathBuf {
    library
        .join(METADATA_SUBDIR)
        .join(".reading-history-cleared")
}

pub(super) fn finish_clear(library: &Path) -> io::Result<()> {
    let retired = retired_dir(library);
    if read_dir(library, &retired)?.is_some() {
        crate::fs::remove_dir_all(&retired)?;
        crate::fs::sync_dir(library.join(METADATA_SUBDIR))?;
    }
    Ok(())
}

pub(crate) fn clear(library: &Path, _token: WriteToken) -> io::Result<()> {
    finish_clear(library)?;
    let history = history_dir(library);
    if read_dir(library, &history)?.is_none() {
        return Ok(());
    }
    crate::fs::rename(history, retired_dir(library))?;
    visits::forget(library);
    crate::fs::sync_dir(library.join(METADATA_SUBDIR))?;
    finish_clear(library)
}

/// Whether there is history that Clear History would remove.
pub fn has_saved_history(library: &Path) -> io::Result<bool> {
    Ok(navigation::has_destinations(library)?
        || visits::with_visits(library, |visits| !visits.is_empty())?)
}

fn read_dir(library: &Path, directory: &Path) -> io::Result<Option<ReadDir>> {
    check_parents(library, &directory.join("visit"))?;
    match crate::fs::read_dir(directory) {
        Ok(records) => Ok(Some(records)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// List prior local years with visits, latest first.
pub fn list_years(library: &Path) -> io::Result<Vec<i32>> {
    let current = Local::now().year();
    let years: BTreeSet<i32> = visits::with_visits(library, |visits| {
        visits
            .iter()
            .map(|visit| visit.visited_at.with_timezone(&Local).year())
            .filter(|year| *year < current)
            .collect()
    })?;
    Ok(years.into_iter().rev().collect())
}

/// Record a visit and return its saved time, or `None` when nothing was recorded.
pub(crate) fn record_visit(
    library: &Path,
    entry_id: &str,
    visited_at: DateTime<Utc>,
    article_view: Option<ArticleView>,
    token: WriteToken,
) -> Result<Option<VisitTime>, crate::library_writer::WriterError> {
    use crate::persistence::entries::EntryError;
    if !is_safe_id(entry_id) || entry_id == "." {
        return Err(EntryError::InvalidId.into());
    }
    if !LibraryManifest::read(library)?.is_some_and(|manifest| manifest.reading_history()) {
        return Ok(None);
    }
    let Some(entry) =
        super::resolve_entry_path_sync(library, entry_id).map_err(EntryError::from)?
    else {
        return Ok(None);
    };
    check_parents(library, &entry).map_err(EntryError::from)?;
    let metadata = crate::fs::symlink_metadata(&entry).map_err(EntryError::from)?;
    if !metadata.is_file() {
        return Err(EntryError::NotFound.into());
    }
    append_visit(library, entry_id, visited_at, article_view, Some(token))
        .map_err(EntryError::from)
        .map_err(Into::into)
}

/// `None` when the ID is not one that Xaga gives an article, so nothing was recorded.
fn append_visit(
    library: &Path,
    entry_id: &str,
    visited_at: DateTime<Utc>,
    view: Option<ArticleView>,
    token: Option<WriteToken>,
) -> io::Result<Option<VisitTime>> {
    let Some(id) = ArticleId::parse(entry_id.as_bytes()) else {
        return Ok(None);
    };
    let visited_at = visited_at.trunc_subsecs(6);
    let visit = Visit {
        visited_at,
        id,
        view,
    };
    visits::append(library, &visit, token)?;
    Ok(Some(visited_at))
}

/// Read a bounded regular file, or `None` when it does not exist.
fn read_record(library: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    check_parents(library, path)?;
    match crate::fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.is_file() => return Err(io::Error::from(ErrorKind::InvalidData)),
        Ok(_) => {}
    }
    let mut data = Vec::new();
    crate::fs::open(path)?
        .take(MAX_RECORD_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_RECORD_BYTES {
        return Err(io::Error::from(ErrorKind::InvalidData));
    }
    Ok(Some(data))
}

/// Removes the visits to these articles and their Back/Forward destinations.
pub(crate) fn remove_articles(
    library: &Path,
    entry_ids: &HashSet<String>,
    token: WriteToken,
) -> io::Result<()> {
    // An unfinished navigation write can hold a visit, so finish it first.
    navigation::finish_pending(library)?;
    visits::remove(library, entry_ids, Some(token))?;
    navigation::remove_entries(library, entry_ids)
}

/// The latest visit in the period to each article, newest first. An article's older
/// visits do not make it appear again.
async fn list_visits(library: &Path, period: Range<DateTime<Utc>>) -> io::Result<Vec<Visit>> {
    let library = library.to_owned();
    tokio::task::spawn_blocking(move || {
        let latest = visits::with_visits(&library, |visits| {
            let mut latest: HashMap<ArticleId, Visit> = HashMap::new();
            for visit in visits {
                if period.contains(&visit.visited_at)
                    && latest
                        .get(&visit.id)
                        .is_none_or(|other| other.visited_at <= visit.visited_at)
                {
                    latest.insert(visit.id, *visit);
                }
            }
            latest
        })?;
        let mut visits: Vec<Visit> = latest.into_values().collect();
        visits.sort_unstable_by_key(|visit| std::cmp::Reverse((visit.visited_at, visit.id)));
        Ok(visits)
    })
    .await
    .map_err(io::Error::other)?
}

struct VisitFilter {
    filter: EntityFilter,
    text: String,
    /// The only articles whose files are read.
    among: Option<HashSet<String>>,
}

impl VisitFilter {
    fn matches(&self, entry: &crate::types::Entry) -> bool {
        matches_filter(entry, &self.filter)
            && (self.text.is_empty()
                || crate::query::library_filter::matches_text(
                    &entry.title_text(),
                    Some(&entry.url),
                    entry
                        .summary
                        .as_deref()
                        .map(crate::html_text::html_to_text)
                        .as_deref(),
                    &self.text,
                ))
    }
}

/// List every article visited in a period, latest visit first, each with that visit.
/// Articles in Trash are among them unless a filter applies. Only the files of the
/// articles in `among` are read, when it is given.
pub async fn list_entries(
    library: &Path,
    period: HistoryPeriod,
    as_of: &str,
    filter: EntityFilter,
    text: String,
    among: Option<HashSet<String>>,
) -> Result<Vec<VisitedEntry>, crate::persistence::entries::EntryError> {
    use crate::persistence::entries::{
        EntryError, read_entry_metadata, read_trashed_entry_metadata,
    };
    let as_of = as_of
        .parse()
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let bounds = period
        .local_bounds(as_of)
        .ok_or_else(|| io::Error::from(ErrorKind::InvalidInput))?;
    let filter =
        (filter != EntityFilter::All || !text.is_empty() || among.is_some()).then(|| VisitFilter {
            filter,
            text: text.to_lowercase(),
            among,
        });
    let visits = list_visits(library, bounds).await?;
    let mut entries = Vec::new();
    for visit in visits {
        let id = visit.id.as_str();
        if filter
            .as_ref()
            .and_then(|filter| filter.among.as_ref())
            .is_some_and(|among| !among.contains(id))
        {
            continue;
        }
        let entry = match read_entry_metadata(library, id).await {
            Err(EntryError::NotFound) if filter.is_none() => {
                read_trashed_entry_metadata(library, id).await
            }
            result => result,
        };
        match entry {
            Ok(entry) if filter.as_ref().is_none_or(|filter| filter.matches(&entry)) => entries
                .push(VisitedEntry {
                    entry,
                    visited_at: visit.visited_at,
                    article_view: visit.view,
                }),
            Ok(_) | Err(EntryError::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(entries)
}

/// The articles visited in each of some periods, in the order requested.
pub(crate) struct VisitedArticles(Vec<HashSet<ArticleId>>);

impl VisitedArticles {
    /// Whether an article was visited in any of the periods.
    pub(crate) fn matcher(&self) -> impl Fn(&str) -> bool + use<> {
        let visited: HashSet<ArticleId> = self.0.iter().flatten().copied().collect();
        move |id| ArticleId::parse(id.as_bytes()).is_some_and(|id| visited.contains(&id))
    }

    /// How many articles each period has, or how many of `among`.
    pub(crate) fn count(&self, among: Option<&HashSet<String>>) -> Vec<usize> {
        self.0
            .iter()
            .map(|ids| match among {
                Some(among) => ids.iter().filter(|id| among.contains(id.as_str())).count(),
                None => ids.len(),
            })
            .collect()
    }
}

/// How many articles each period lists, or how many of `among`. A period without
/// bounds at `as_of` counts zero.
///
/// It reads no article files, so that it stays cheap. An article whose file was
/// deleted outside Xaga is still counted although [`list_entries`] skips it. That is
/// intended; see `docs/architecture/library/library_layout.md`.
pub async fn count_entries(
    library: &Path,
    periods: Vec<HistoryPeriod>,
    as_of: &str,
    among: Option<&HashSet<String>>,
) -> io::Result<Vec<usize>> {
    Ok(visited_articles(library, periods, as_of)
        .await?
        .count(among))
}

/// Reads which articles were visited in each period. A period without bounds at `as_of`
/// has none.
pub(crate) async fn visited_articles(
    library: &Path,
    periods: Vec<HistoryPeriod>,
    as_of: &str,
) -> io::Result<VisitedArticles> {
    let as_of = as_of
        .parse()
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let bounds: Vec<_> = periods
        .into_iter()
        .map(|period| period.local_bounds(as_of))
        .collect();
    let library = library.to_owned();
    let visited = tokio::task::spawn_blocking(move || {
        visits::with_visits(&library, |visits| {
            let mut visited = vec![HashSet::new(); bounds.len()];
            for visit in visits {
                for (ids, period) in visited.iter_mut().zip(&bounds) {
                    if period
                        .as_ref()
                        .is_some_and(|period| period.contains(&visit.visited_at))
                    {
                        ids.insert(visit.id);
                    }
                }
            }
            visited
        })
    })
    .await
    .map_err(io::Error::other)??;
    Ok(VisitedArticles(visited))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        embeddings::{EmbeddingEntry, EmbeddingsDb},
        library,
        library_writer::LibraryWriter,
        query::history,
        types::Kind,
    };
    use chrono::TimeZone;
    use std::fs;

    #[test]
    fn local_and_elapsed_periods_diverge_on_a_clock_change() {
        let zone = chrono_tz::America::New_York;
        let now = Utc.with_ymd_and_hms(2025, 3, 9, 17, 0, 0).unwrap();
        let local_midnight = Utc.with_ymd_and_hms(2025, 3, 9, 5, 0, 0).unwrap();
        assert_eq!(
            HistoryPeriod::Today.bounds(now, &zone).unwrap().start,
            local_midnight
        );
        assert_eq!(
            HistoryPeriod::LastSevenDays
                .bounds(now, &zone)
                .unwrap()
                .start,
            now - Duration::hours(168),
        );
        let prior_year = HistoryPeriod::Year { year: 2024 }
            .bounds(now, &zone)
            .unwrap();
        assert_eq!(
            prior_year.end,
            Utc.with_ymd_and_hms(2025, 1, 1, 5, 0, 0).unwrap()
        );
    }

    fn article_id(name: &str) -> String {
        crate::util::url_hash12(&format!("https://example.org/{name}"))
    }

    fn write_article(library: &Path, id: &str, is_unread: bool, color: &str) {
        let path = library::entry_path(library, id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            format!(
                "---\nsource: https://example.org/{id}\ntitle: {id}\nis_unread: {is_unread}\ncolor: {color}\n---\n\nBody\n"
            ),
        )
        .unwrap();
    }

    /// Each listed article with whether it is in Trash and the view it opens in.
    async fn list(
        library: &Path,
        period: HistoryPeriod,
        filter: EntityFilter,
        among: Option<HashSet<String>>,
    ) -> Vec<(String, bool, Option<ArticleView>)> {
        let as_of = Utc::now().to_rfc3339();
        list_entries(library, period, &as_of, filter, String::new(), among)
            .await
            .unwrap()
            .into_iter()
            .map(|visited| {
                (
                    visited.entry.id,
                    visited.entry.is_trashed,
                    visited.article_view,
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn an_article_in_trash_stays_in_all_until_it_is_permanently_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let version = library::LibraryVersion::new(0, 32);
        let lock = library::open(&LibraryLocation::local(dir), version)
            .unwrap()
            .unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir), lock);
        let id = article_id("visited");
        write_article(dir, &id, true, "blue");
        writer
            .record_history_visit(id.clone(), None, None)
            .await
            .unwrap();
        assert!(!has_saved_history(dir).unwrap(), "recording is off");
        writer.set_reading_history(version, true).await.unwrap();
        writer
            .record_history_visit(id.clone(), None, None)
            .await
            .unwrap();

        let among = || Some(HashSet::from([id.clone()]));
        let filtered = [
            (EntityFilter::Saved, None),
            (EntityFilter::Unread, None),
            (EntityFilter::All, among()),
        ];
        let period = HistoryPeriod::LastSevenDays;
        for is_trashed in [false, true, false] {
            if is_trashed != library::entry_path(&library::trash_dir(dir), &id).exists() {
                writer.move_article(id.clone(), is_trashed).await.unwrap();
            }
            let listed = vec![(id.clone(), is_trashed, None)];
            assert_eq!(list(dir, period, EntityFilter::All, None).await, listed);
            for (filter, among) in filtered.clone() {
                let expected = if is_trashed { vec![] } else { listed.clone() };
                assert_eq!(list(dir, period, filter, among).await, expected);
            }
        }
        writer.move_article(id.clone(), true).await.unwrap();
        // Emptying Trash removes history whether or not recording is on.
        writer.set_reading_history(version, false).await.unwrap();
        writer.empty_trash(vec![id]).await.unwrap();
        assert!(!has_saved_history(dir).unwrap());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_period_lists_each_article_once_at_its_latest_qualifying_visit() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let first = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
        let next_year = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let [a, b, c] = ["a", "b", "c"].map(article_id);
        for (id, visited_at) in [
            (&a, first),
            (&b, first + Duration::minutes(1)),
            (&c, first + Duration::minutes(2)),
            (&a, first + Duration::minutes(3)),
            // Neither a visit outside the period nor an older one moves an article.
            (&b, next_year),
            (&c, first),
        ] {
            append_visit(library, id, visited_at, None, None).unwrap();
        }
        let listed: Vec<_> = list_visits(library, first..next_year)
            .await
            .unwrap()
            .into_iter()
            .map(|visit| (visit.id.as_str().to_owned(), visit.visited_at))
            .collect();
        assert_eq!(
            listed,
            [
                (a, first + Duration::minutes(3)),
                (c, first + Duration::minutes(2)),
                (b, first + Duration::minutes(1)),
            ]
        );
    }

    #[tokio::test]
    async fn each_period_lists_an_article_with_the_view_of_its_own_visit() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let version = library::LibraryVersion::new(0, 32);
        let lock = library::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
        writer.set_reading_history(version, true).await.unwrap();
        let [id, older] = ["article", "older"].map(article_id);
        for id in [&id, &older] {
            write_article(library, id, false, "");
        }
        let now = Utc::now();
        let last_year = HistoryPeriod::Year {
            year: now.with_timezone(&Local).year() - 1,
        };
        let earlier = last_year.local_bounds(now).unwrap().start + Duration::days(40);
        for (id, visited_at, view) in [
            (&older, earlier, None),
            (&id, earlier + Duration::days(1), Some(ArticleView::Reader)),
        ] {
            writer
                .record_history_visit(id.clone(), Some(visited_at), view)
                .await
                .unwrap();
        }
        let save = async |view: &str, from_history: bool, replace: bool| {
            let edit = serde_json::from_value(serde_json::json!({
                "action": "save",
                "replace": replace,
                "recordVisit": true,
                "destination": {
                    "entryId": id,
                    "articleView": view,
                    "openedFromHistory": from_history,
                },
            }));
            let result = writer
                .edit_history_navigation(edit.unwrap())
                .await
                .unwrap()
                .unwrap();
            let result = serde_json::to_value(result).unwrap();
            serde_json::from_value::<Option<VisitTime>>(result["visitedAt"].clone()).unwrap()
        };
        let visit_count = || visits::with_visits(library, |visits| visits.len()).unwrap();

        let opened = save("reader", false, false).await.unwrap();
        // Switching views records another visit, at its own time.
        let switched = save("summary", false, true).await.unwrap();
        assert!(switched > opened);
        assert_eq!(visit_count(), 4);
        // Neither opening from History nor switching there records one.
        assert_eq!(save("reader", true, false).await, None);
        assert_eq!(save("summary", true, true).await, None);
        assert_eq!(visit_count(), 4);

        let all = EntityFilter::All;
        assert_eq!(
            list(library, HistoryPeriod::LastSevenDays, all, None).await,
            [(id.clone(), false, Some(ArticleView::Summary))]
        );
        assert_eq!(
            list(library, last_year, all, None).await,
            [
                (id.clone(), false, Some(ArticleView::Reader)),
                (older, false, None)
            ]
        );
        assert_eq!(
            list_years(library).unwrap(),
            [now.with_timezone(&Local).year() - 1]
        );

        writer.clear_reading_history().await.unwrap();
        assert!(!has_saved_history(library).unwrap());
        writer.shutdown().await;
    }

    fn index_row(id: &str, is_unread: bool, color: &str, is_trashed: bool) -> EmbeddingEntry {
        EmbeddingEntry {
            id: id.into(),
            kind: Kind::Entry,
            source: format!("https://example.org/{id}"),
            title: id.into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            published_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            checksum: "checksum".into(),
            reference: String::new(),
            color: color.into(),
            summary: String::new(),
            tags: Vec::new(),
            topics: Vec::new(),
            entities: Vec::new(),
            feeds: vec![],
            feed_details: None,
            imported_at: String::new(),
            has_comment: false,
            is_unread,
            is_favorite: false,
            is_trashed,
            vector: None,
        }
    }

    #[tokio::test]
    async fn the_text_filter_matches_summaries_as_the_user_sees_them() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let now = Utc::now();
        for (name, summary) in [
            (
                "shapes",
                "<p>Learn <b>shapes</b></p><script>steal()</script>",
            ),
            ("canvas", "<p>Drawing with &lt;canvas&gt;</p>"),
        ] {
            let id = article_id(name);
            let path = library::entry_path(library, &id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let raw = format!(
                "---\nid: {id}\nsource: https://example.org/{name}\ntitle: T\nsummary: {}\n---\n\nBody\n",
                serde_json::to_string(summary).unwrap()
            );
            std::fs::write(path, raw).unwrap();
            append_visit(library, &id, now, None, None).unwrap();
        }
        let as_of = now.to_rfc3339();
        for (typed, expected) in [
            ("learn shapes", vec!["shapes"]),
            ("with <canvas>", vec!["canvas"]),
            ("<script", vec![]),
            ("<p>", vec![]),
            ("steal", vec![]),
            ("", vec!["shapes", "canvas"]),
        ] {
            let found = list_entries(
                library,
                HistoryPeriod::LastThirtyDays,
                &as_of,
                EntityFilter::All,
                typed.into(),
                None,
            );
            let found = serde_json::to_value(found.await.unwrap()).unwrap();
            let found: HashSet<String> = found
                .as_array()
                .unwrap()
                .iter()
                .map(|visited| visited["entry"]["id"].as_str().unwrap().to_owned())
                .collect();
            let expected: HashSet<String> = expected.into_iter().map(article_id).collect();
            assert_eq!(found, expected, "typed {typed}");
        }
    }

    #[tokio::test]
    async fn counts_equal_the_articles_each_filter_lists() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let now = Utc::now();
        let last_year = HistoryPeriod::Year {
            year: now.with_timezone(&Local).year() - 1,
        };
        let earlier = last_year.local_bounds(now).unwrap().start + Duration::days(40);
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let articles = [
            ("saved", "blue", false, false),
            ("also saved", "red", true, false),
            ("plain", "", true, false),
            ("saved in trash", "blue", true, true),
        ]
        .map(|(name, color, is_unread, is_trashed)| {
            (article_id(name), color, is_unread, is_trashed)
        });
        db.create_batch(
            articles
                .iter()
                .map(|(id, color, is_unread, is_trashed)| {
                    index_row(id, *is_unread, color, *is_trashed)
                })
                .chain([index_row(&article_id("never visited"), true, "", false)])
                .collect(),
        )
        .await
        .unwrap();
        for (id, color, is_unread, is_trashed) in &articles {
            let root = if *is_trashed {
                library::trash_dir(library)
            } else {
                library.to_owned()
            };
            write_article(&root, id, *is_unread, color);
            for visited_at in [now, now - Duration::seconds(1)] {
                append_visit(library, id, visited_at, None, None).unwrap();
            }
        }
        append_visit(library, &articles[1].0, earlier, None, None).unwrap();
        let year_before = HistoryPeriod::Year {
            year: now.with_timezone(&Local).year() - 2,
        };
        let earliest = year_before.local_bounds(now).unwrap().start + Duration::days(40);
        append_visit(library, &articles[0].0, earliest, None, None).unwrap();

        let periods = [
            HistoryPeriod::LastThirtyDays,
            last_year,
            year_before,
            // A year that has not ended has no bounds.
            HistoryPeriod::Year { year: 9999 },
        ];
        let as_of = now.to_rfc3339();
        let saved = db.saved_ids().await.unwrap();
        for (filter, among, expected) in [
            (EntityFilter::All, None, [4, 1, 1, 0]),
            (EntityFilter::Saved, Some(&saved), [2, 1, 1, 0]),
            (EntityFilter::Unread, None, [2, 1, 0, 0]),
        ] {
            let counts = if filter == EntityFilter::Unread {
                history::count_unread(library, &db, periods.to_vec(), &as_of).await
            } else {
                count_entries(library, periods.to_vec(), &as_of, among).await
            }
            .unwrap();
            assert_eq!(counts, expected);
            for (period, count) in periods.into_iter().zip(counts) {
                let listed = list_entries(library, period, &as_of, filter, String::new(), None)
                    .await
                    .map_or(0, |entries| entries.len());
                assert_eq!(listed, count, "{period:?} {filter:?}");
            }
        }

        // The IDs that spare the list the other files are the ones it lists.
        for period in &periods[..3] {
            let ids = history::list_unread_ids(library, &db, *period, &as_of)
                .await
                .unwrap();
            let listed = list(library, *period, EntityFilter::Unread, None).await;
            let listed: HashSet<String> = listed.into_iter().map(|(id, ..)| id).collect();
            assert_eq!(ids, listed);
        }

        // Until the index applies a change, the list leaves out an article that was
        // marked unread, and the file still decides about one that was read.
        write_article(library, &articles[0].0, true, "blue");
        write_article(library, &articles[2].0, false, "");
        let ids = history::list_unread_ids(library, &db, periods[0], &as_of)
            .await
            .unwrap();
        assert_eq!(
            list(library, periods[0], EntityFilter::Unread, Some(ids)).await,
            [(articles[1].0.clone(), false, None)]
        );
    }

    #[tokio::test]
    #[ignore = "explicit two-million-row History count measurement"]
    async fn history_counts_at_design_scale() {
        use std::{fmt::Write, time::Instant};
        const ROWS: usize = 2_000_000;
        let visited: usize =
            std::env::var("XAGA_HISTORY_ARTICLES").map_or(100_000, |value| value.parse().unwrap());
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let now = Utc::now();
        let id = |index: usize| crate::util::url_hash12(&format!("https://example.org/{index}"));
        // Three visits to each article, ten days apart, each with one change of view.
        let mut history = String::from("xaga-history");
        for visit in (0..3).rev() {
            let visited_at = (now - Duration::days(visit * 10)).timestamp_micros();
            for index in 0..visited {
                let id = id(index * (ROWS / visited));
                write!(history, "\n{visited_at} {id} S\n{visited_at} {id} R").unwrap();
            }
        }
        fs::create_dir_all(history_dir(library)).unwrap();
        fs::write(visits::path(library), &history).unwrap();
        let records = visited * 6;

        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        for base in (0..ROWS).step_by(25_000) {
            db.create_batch(
                (base..base + 25_000)
                    .map(|i| index_row(&id(i), false, if i % 40 == 0 { "blue" } else { "" }, false))
                    .collect(),
            )
            .await
            .unwrap();
        }
        db.create_missing_indexes().await.unwrap();
        println!(
            "history_counts fixture rows={ROWS} visited={visited} records={records} bytes={}",
            history.len()
        );
        let periods = vec![
            HistoryPeriod::Today,
            HistoryPeriod::LastSevenDays,
            HistoryPeriod::LastThirtyDays,
            HistoryPeriod::YearToDate,
        ];
        let as_of = now.to_rfc3339();
        for run in ["first", "second", "third"] {
            let start = Instant::now();
            let read = visits::with_visits(library, |visits| visits.len()).unwrap();
            let read_ms = start.elapsed().as_millis();
            assert_eq!(read, records);
            let start = Instant::now();
            let all = count_entries(library, periods.clone(), &as_of, None)
                .await
                .unwrap();
            let all_ms = start.elapsed().as_millis();
            let start = Instant::now();
            let saved_ids = db.saved_ids().await.unwrap();
            let query_ms = start.elapsed().as_millis();
            let saved = count_entries(library, periods.clone(), &as_of, Some(&saved_ids))
                .await
                .unwrap();
            println!(
                "history_counts run={run} read_ms={read_ms} all_ms={all_ms} \
                 saved_query_ms={query_ms} saved_total_ms={} all={all:?} saved={saved:?}",
                start.elapsed().as_millis()
            );
        }
    }
}
