//! Authoritative visit timestamps. The library writer owns changes to these files.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap},
    fs::{self, ReadDir},
    io::{self, ErrorKind},
    ops::Range,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use super::{
    LibraryManifest, METADATA_SUBDIR,
    trash::{check_parents, ensure_parents},
};
use crate::{library_writer::WriteToken, persistence::entries::is_safe_id};

pub mod navigation;
pub(super) use navigation::finish_pending as finish_navigation;

const PAGE_SIZE: usize = 128;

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

/// The position of a visit in a descending History result.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryPosition {
    visited_at: DateTime<Utc>,
    entry_id: String,
}

fn history_dir(library: &Path) -> PathBuf {
    library.join(METADATA_SUBDIR).join("reading-history")
}

fn visits_dir(library: &Path) -> PathBuf {
    history_dir(library).join("visits")
}

fn retired_dir(library: &Path) -> PathBuf {
    library
        .join(METADATA_SUBDIR)
        .join(".reading-history-cleared")
}

pub(super) fn finish_clear(library: &Path) -> io::Result<()> {
    let retired = retired_dir(library);
    if read_dir(library, &retired)?.is_some() {
        fs::remove_dir_all(&retired)?;
        fs::File::open(library.join(METADATA_SUBDIR))?.sync_all()?;
    }
    Ok(())
}

pub(crate) fn clear(library: &Path, _token: WriteToken) -> io::Result<()> {
    finish_clear(library)?;
    let history = history_dir(library);
    if read_dir(library, &history)?.is_none() {
        return Ok(());
    }
    fs::rename(history, retired_dir(library))?;
    fs::File::open(library.join(METADATA_SUBDIR))?.sync_all()?;
    finish_clear(library)
}

/// Detect retained visit data without materializing its records.
pub fn has_saved_history(library: &Path) -> io::Result<bool> {
    if navigation::has_destinations(library)? {
        return Ok(true);
    }
    let Some(entries) = read_dir(library, &visits_dir(library))? else {
        return Ok(false);
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        if let Some(visits) = read_dir(library, &entry.path())? {
            for visit in visits {
                let visit = visit?;
                if visit
                    .file_name()
                    .to_str()
                    .and_then(parse_timestamp)
                    .is_some()
                    && visit.file_type()?.is_file()
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn read_dir(library: &Path, directory: &Path) -> io::Result<Option<ReadDir>> {
    check_parents(library, &directory.join("visit"))?;
    match fs::read_dir(directory) {
        Ok(records) => Ok(Some(records)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// List prior local years with visits for articles still available to browse.
pub fn list_years(library: &Path) -> io::Result<Vec<i32>> {
    let current = Local::now().year();
    let mut years = BTreeSet::new();
    let Some(entries) = read_dir(library, &visits_dir(library))? else {
        return Ok(Vec::new());
    };
    for entry in entries {
        let entry = entry?;
        let Some(_) = available_entry(library, &entry)? else {
            continue;
        };
        let Some(visits) = read_dir(library, &entry.path())? else {
            continue;
        };
        for visit in visits {
            let visit = visit?;
            if let Some(timestamp) = timestamp_from_visit(&visit)? {
                let year = timestamp.with_timezone(&Local).year();
                if year < current {
                    years.insert(year);
                }
            }
        }
    }
    Ok(years.into_iter().rev().collect())
}

fn available_entry(library: &Path, entry: &fs::DirEntry) -> io::Result<Option<String>> {
    let Ok(entry_id) = entry.file_name().into_string() else {
        return Ok(None);
    };
    if !is_safe_id(&entry_id) || !entry.file_type()?.is_dir() {
        return Ok(None);
    }
    let Some(path) = super::resolve_entry_path_sync(library, &entry_id)? else {
        return Ok(None);
    };
    check_parents(library, &path)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(entry_id)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn timestamp_from_visit(visit: &fs::DirEntry) -> io::Result<Option<DateTime<Utc>>> {
    let Some(timestamp) = visit.file_name().to_str().and_then(parse_timestamp) else {
        return Ok(None);
    };
    Ok(visit.file_type()?.is_file().then_some(timestamp))
}

pub(crate) fn record_visit(
    library: &Path,
    entry_id: &str,
    visited_at: DateTime<Utc>,
    _token: WriteToken,
) -> Result<(), crate::library_writer::WriterError> {
    use crate::persistence::entries::EntryError;
    if !is_safe_id(entry_id) || entry_id == "." {
        return Err(EntryError::InvalidId.into());
    }
    if !LibraryManifest::read(library)?.is_some_and(|manifest| manifest.reading_history()) {
        return Ok(());
    }
    let Some(entry) =
        super::resolve_entry_path_sync(library, entry_id).map_err(EntryError::from)?
    else {
        return Ok(());
    };
    check_parents(library, &entry).map_err(EntryError::from)?;
    if !fs::symlink_metadata(&entry)
        .map_err(EntryError::from)?
        .is_file()
    {
        return Err(EntryError::NotFound.into());
    }
    write_visit_marker(library, entry_id, visited_at).map_err(EntryError::from)?;
    Ok(())
}

fn write_visit_marker(library: &Path, entry_id: &str, visited_at: DateTime<Utc>) -> io::Result<()> {
    let marker = visits_dir(library)
        .join(entry_id)
        .join(format!("{}.visit", visited_at.timestamp_micros()));
    check_parents(library, &marker)?;
    if marker.parent().is_some_and(|parent| !parent.exists()) {
        ensure_parents(library, &marker)?;
    }
    crate::fs::write_atomic(&marker, b"")
}

pub(crate) fn remove_visits(
    library: &Path,
    entry_id: &str,
    _token: WriteToken,
) -> Result<(), crate::persistence::entries::EntryError> {
    use crate::persistence::entries::EntryError;
    if !is_safe_id(entry_id) || entry_id == "." {
        return Err(EntryError::InvalidId);
    }
    navigation::remove_entry(library, entry_id)?;
    let directory = visits_dir(library).join(entry_id);
    if read_dir(library, &directory)?.is_some() {
        fs::remove_dir_all(&directory)?;
    }
    let visits = visits_dir(library);
    if read_dir(library, &visits)?.is_some() {
        fs::File::open(visits)?.sync_all()?;
    }
    Ok(())
}

/// Read up to one page of the latest qualifying visit per entry. The exclusive
/// cursor applies to each entry’s latest qualifying visit, so older visits
/// cannot make the same entry reappear on a later page.
async fn list_visits(
    library: &Path,
    period: Range<DateTime<Utc>>,
    after: Option<&HistoryPosition>,
    filter: Option<&VisitFilter>,
) -> io::Result<(Vec<HistoryPosition>, bool)> {
    let candidate_limit = PAGE_SIZE + 1;
    let mut page: BinaryHeap<Reverse<HistoryPosition>> =
        BinaryHeap::with_capacity(candidate_limit + 1);
    let Some(mut entries) = read_dir(library, &visits_dir(library))? else {
        return Ok((Vec::new(), false));
    };
    loop {
        let scan_library = library.to_owned();
        let period = period.clone();
        let scanned = tokio::task::spawn_blocking(move || {
            let mut candidates = Vec::new();
            let mut exhausted = true;
            for entry in (&mut entries).take(PAGE_SIZE) {
                exhausted = false;
                if let Some(candidate) = latest_visit(&scan_library, entry?, &period)? {
                    candidates.push(candidate);
                }
            }
            Ok::<_, io::Error>((entries, candidates, exhausted))
        })
        .await
        .map_err(io::Error::other)??;
        let (remaining, candidates, exhausted) = scanned;
        entries = remaining;
        for position in candidates {
            if after.is_none_or(|cursor| &position < cursor)
                && (page.len() < candidate_limit
                    || page.peek().is_some_and(|Reverse(worst)| &position > worst))
            {
                if let Some(filter) = filter
                    && !filter.matches(library, &position.entry_id).await?
                {
                    continue;
                }
                page.push(Reverse(position));
                if page.len() > candidate_limit {
                    page.pop();
                }
            }
        }
        if exhausted {
            break;
        }
    }
    let has_more = page.len() > PAGE_SIZE;
    let positions = page
        .into_sorted_vec()
        .into_iter()
        .take(PAGE_SIZE)
        .map(|Reverse(visit)| visit)
        .collect();
    Ok((positions, has_more))
}

fn latest_visit(
    library: &Path,
    entry: fs::DirEntry,
    period: &Range<DateTime<Utc>>,
) -> io::Result<Option<HistoryPosition>> {
    let Some(entry_id) = available_entry(library, &entry)? else {
        return Ok(None);
    };
    let Some(visits) = read_dir(library, &entry.path())? else {
        return Ok(None);
    };
    let mut latest = None;
    for visit in visits {
        if let Some(timestamp) = timestamp_from_visit(&visit?)?
            && period.contains(&timestamp)
        {
            latest = latest.max(Some(timestamp));
        }
    }
    Ok(latest.map(|visited_at| HistoryPosition {
        visited_at,
        entry_id,
    }))
}

struct VisitFilter {
    saved_only: bool,
    text: String,
}

impl VisitFilter {
    async fn matches(&self, library: &Path, id: &str) -> io::Result<bool> {
        use crate::persistence::entries::{EntryError, read_entry_metadata};
        let entry = match read_entry_metadata(library, id).await {
            Ok(entry) => entry,
            Err(EntryError::NotFound) => return Ok(false),
            Err(_) => return Err(io::Error::from(ErrorKind::InvalidData)),
        };
        Ok((!self.saved_only || entry.color.is_some())
            && (self.text.is_empty()
                || entry.title.to_lowercase().contains(&self.text)
                || entry.url.to_lowercase().contains(&self.text)
                || entry
                    .description
                    .is_some_and(|value| value.to_lowercase().contains(&self.text))))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    entries: Vec<crate::types::Entry>,
    next: Option<HistoryPosition>,
}

/// Fetch a bounded page of locally available article metadata.
pub async fn list_entries(
    library: &Path,
    period: HistoryPeriod,
    as_of: &str,
    after: Option<HistoryPosition>,
    saved_only: bool,
    text: String,
) -> Result<HistoryPage, crate::persistence::entries::EntryError> {
    use crate::persistence::entries::{EntryError, read_entry_metadata};
    let as_of = as_of
        .parse()
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let bounds = period
        .local_bounds(as_of)
        .ok_or_else(|| io::Error::from(ErrorKind::InvalidInput))?;
    let filter = (saved_only || !text.is_empty()).then(|| VisitFilter {
        saved_only,
        text: text.to_lowercase(),
    });
    let (positions, has_more) =
        list_visits(library, bounds, after.as_ref(), filter.as_ref()).await?;
    let mut entries = Vec::with_capacity(positions.len());
    let next = if has_more {
        positions.last().cloned()
    } else {
        None
    };
    for position in positions {
        match read_entry_metadata(library, &position.entry_id).await {
            Ok(entry) => entries.push(entry),
            Err(EntryError::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(HistoryPage { entries, next })
}

fn parse_timestamp(name: &str) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_micros(name.strip_suffix(".visit")?.parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library, library_writer::LibraryWriter};
    use chrono::TimeZone;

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

    #[tokio::test]
    async fn history_reappears_on_restore_and_is_removed_by_permanent_deletion() {
        use crate::library_writer::Tier;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let version = library::LibraryVersion::new(0, 24);
        let lock = library::open(dir, version).unwrap().unwrap();
        let writer = LibraryWriter::start(dir.to_owned(), lock);
        writer.set_reading_history(version, true).await.unwrap();
        let url = "https://example.org/visited";
        let id = crate::util::url_hash12(url);
        writer
            .write_feed_entry(
                Tier::Interactive,
                None,
                url.into(),
                "Visited article".into(),
                None,
                None,
                None,
            )
            .await
            .unwrap();
        let year_start = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
        let next_year = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        writer
            .record_history_visit(id.clone(), Some(year_start))
            .await
            .unwrap();
        writer
            .record_history_visit(id.clone(), Some(next_year))
            .await
            .unwrap();
        let year = year_start..next_year;
        let (before, _) = list_visits(dir, year.clone(), None, None).await.unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].entry_id, id);
        writer.move_article(id.clone(), true).await.unwrap();
        assert!(has_saved_history(dir).unwrap());
        assert!(
            list_visits(dir, year.clone(), None, None)
                .await
                .unwrap()
                .0
                .is_empty()
        );
        writer.move_article(id.clone(), false).await.unwrap();
        assert_eq!(list_visits(dir, year, None, None).await.unwrap().0, before);
        writer.move_article(id.clone(), true).await.unwrap();
        writer.empty_trash(vec![id]).await.unwrap();
        assert!(!has_saved_history(dir).unwrap());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn period_pages_keep_each_entry_at_its_latest_qualifying_visit() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let version = library::LibraryVersion::new(0, 24);
        let lock = library::open(library, version).unwrap().unwrap();
        let writer = LibraryWriter::start(library.to_owned(), lock);
        let first = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
        let next_year = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let period = first..next_year;
        let entry_path = library::entry_path(library, "sample");
        fs::create_dir_all(entry_path.parent().unwrap()).unwrap();
        fs::write(&entry_path, "sample").unwrap();
        writer
            .record_history_visit("sample".into(), Some(first))
            .await
            .unwrap();
        assert!(
            list_visits(library, period.clone(), None, None)
                .await
                .unwrap()
                .0
                .is_empty()
        );
        writer.set_reading_history(version, true).await.unwrap();
        for index in 0..=PAGE_SIZE {
            let id = format!("entry{index}");
            fs::write(library::entry_path(library, &id), "sample").unwrap();
            let visit = first + chrono::Duration::minutes(index as i64);
            writer.record_history_visit(id, Some(visit)).await.unwrap();
        }
        writer
            .record_history_visit("entry1".into(), Some(next_year))
            .await
            .unwrap();
        writer
            .record_history_visit("entry1".into(), Some(first))
            .await
            .unwrap();
        writer.shutdown().await;
        let (page, has_more) = list_visits(library, period.clone(), None, None)
            .await
            .unwrap();
        assert!(has_more);
        assert_eq!(page.len(), PAGE_SIZE);
        assert!(page.windows(2).all(|pair| pair[0] > pair[1]));
        assert_eq!(page.last().unwrap().entry_id, "entry1");
        let (final_page, has_more) = list_visits(library, period.clone(), page.last(), None)
            .await
            .unwrap();
        assert!(!has_more);
        assert_eq!(final_page.len(), 1);
        assert_eq!(final_page[0].entry_id, "entry0");
        fs::remove_file(library::entry_path(library, "entry1")).unwrap();
        let (remaining, _) = list_visits(library, period, None, None).await.unwrap();
        assert!(remaining.iter().all(|visit| visit.entry_id != "entry1"));
    }
}
