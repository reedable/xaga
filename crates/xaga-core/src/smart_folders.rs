//! Library-local saved criteria and evaluation over saved Entries and annotations.

use chrono::{DateTime, Days, Duration, Local, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::{self, ErrorKind},
    path::Path,
};
use tokio::io::AsyncReadExt;

use crate::{
    domain,
    fs::WalkOutcome,
    library,
    library_writer::{LibraryWriter, WriteToken},
    persistence::{entries::is_safe_id, topics::TopicsError, walk},
    pins::{PinTarget, Pins, PinsError},
    query::topics::list_topic_entities_with_writer,
    tags::{Tags, TagsError},
    types::{EntityFilter, EntitySort, ListEntity},
};

const MAX_STORE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmartFolder {
    id: String,
    name: String,
    criteria: Criteria,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Criteria {
    topic_ids: Vec<String>,
    tag_ids: Vec<String>,
    read_status: Option<ReadStatus>,
    colors: Vec<String>,
    document_type: Option<DocumentType>,
    date_range: Option<DateRange>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ReadStatus {
    Read,
    Unread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum DocumentType {
    Text,
    Pdf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum DateRange {
    LastSevenDays,
    LastThirtyDays,
    Absolute { first: NaiveDate, last: NaiveDate },
}

type Bounds = (DateTime<Utc>, DateTime<Utc>);

impl DateRange {
    fn bounds(&self, now: DateTime<Utc>, zone: &impl TimeZone) -> Result<Bounds, SmartFolderError> {
        match self {
            Self::LastSevenDays => Ok((now - Duration::days(7), now)),
            Self::LastThirtyDays => Ok((now - Duration::days(30), now)),
            Self::Absolute { first, last } => {
                let after_last = last.succ_opt().ok_or(SmartFolderError::Invalid)?;
                if first > last {
                    return Err(SmartFolderError::Invalid);
                }
                Ok((start_of_day(*first, zone)?, start_of_day(after_last, zone)?))
            }
        }
    }
}

fn start_of_day(date: NaiveDate, zone: &impl TimeZone) -> Result<DateTime<Utc>, SmartFolderError> {
    let midnight = date.and_hms_opt(0, 0, 0).ok_or(SmartFolderError::Invalid)?;
    // Some time zones advance their clocks at midnight.
    for hour in 0..24 {
        let start = midnight + Duration::hours(hour);
        if zone.from_local_datetime(&start).earliest().is_some() {
            for minute in (hour.saturating_sub(1) * 60)..=(hour * 60) {
                let instant = midnight + Duration::minutes(minute);
                if let Some(instant) = zone.from_local_datetime(&instant).earliest() {
                    return Ok(instant.with_timezone(&Utc));
                }
            }
        }
    }
    // A skipped calendar day has the same boundary as the following day.
    let next = date
        .checked_add_days(Days::new(1))
        .ok_or(SmartFolderError::Invalid)?;
    zone.from_local_datetime(&next.and_hms_opt(0, 0, 0).ok_or(SmartFolderError::Invalid)?)
        .earliest()
        .map(|date| date.with_timezone(&Utc))
        .ok_or(SmartFolderError::Invalid)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum SmartFolderEdit {
    /// Save a new definition, then add its shortcut at the root.
    Create { folder: SmartFolder },
    /// Replace the name and criteria of an existing definition.
    Save { folder: SmartFolder },
    /// Remove the shortcut, then the definition.
    Delete { id: String },
}

impl SmartFolderEdit {
    pub fn id(&self) -> &str {
        match self {
            Self::Create { folder } | Self::Save { folder } => &folder.id,
            Self::Delete { id } => id,
        }
    }
}

/// Recorded before a two-store change so that it can be finished after interruption.
#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Pending {
    Create { folder: SmartFolder },
    Delete { id: String },
}

#[derive(Debug, thiserror::Error)]
pub enum SmartFolderError {
    #[error("invalid Smart Folder ID, name, criteria, or store")]
    Invalid,
    #[error("Smart Folder not found")]
    NotFound,
    #[error("the Smart Folders affected by this change have changed")]
    ImpactChanged,
    #[error(transparent)]
    Pins(#[from] PinsError),
    #[error("unavailable Smart Folder criteria (Topic IDs: {topic_ids:?}, Tag IDs: {tag_ids:?})")]
    MissingCriteria {
        topic_ids: Vec<String>,
        tag_ids: Vec<String>,
    },
    #[error("could not enumerate all saved Entries")]
    Incomplete,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Topic(#[from] TopicsError),
    #[error(transparent)]
    Tags(#[from] TagsError),
}

impl SmartFolderError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Invalid => "smart-folder:invalid",
            Self::NotFound => "smart-folder:not-found",
            Self::ImpactChanged => "smart-folder:impact-changed",
            Self::MissingCriteria { .. } => "smart-folder:missing-criteria",
            _ => "smart-folder:unavailable",
        }
    }

    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            Self::Invalid => "The Smart Folder has an invalid name or criteria.",
            Self::NotFound => "This Smart Folder is unavailable.",
            Self::ImpactChanged => "The affected Smart Folders changed. Review them again.",
            Self::MissingCriteria { .. } => "Some saved Topics or Tags are unavailable.",
            _ => "Xaga couldn’t read or save the Smart Folder.",
        }
    }
}

impl SmartFolder {
    fn validate(&self) -> Result<(), SmartFolderError> {
        if !is_safe_id(&self.id)
            || self.name.trim().is_empty()
            || self
                .criteria
                .topic_ids
                .iter()
                .chain(&self.criteria.tag_ids)
                .any(|id| !is_safe_id(id))
            || self
                .criteria
                .colors
                .iter()
                .any(|color| !crate::domain::COLOR_NAMES.contains(&color.as_str()))
        {
            return Err(SmartFolderError::Invalid);
        }
        if let Some(DateRange::Absolute { first, last }) = &self.criteria.date_range {
            if first > last || last.succ_opt().is_none() {
                return Err(SmartFolderError::Invalid);
            }
        }
        Ok(())
    }
}

pub async fn list(library_dir: &Path) -> Result<Vec<SmartFolder>, SmartFolderError> {
    let path = library::smart_folders_path(library_dir);
    match tokio::fs::symlink_metadata(&path).await {
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_STORE_BYTES => {}
        Ok(_) => return Err(SmartFolderError::Invalid),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut bytes = Vec::new();
    tokio::fs::File::open(path)
        .await?
        .take(MAX_STORE_BYTES + 1)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() as u64 > MAX_STORE_BYTES {
        return Err(SmartFolderError::Invalid);
    }
    let folders: Vec<SmartFolder> = serde_json::from_slice(&bytes)?;
    let mut ids = HashSet::new();
    for folder in &folders {
        folder.validate()?;
        if !ids.insert(&folder.id) {
            return Err(SmartFolderError::Invalid);
        }
    }
    Ok(folders)
}

pub(crate) async fn edit(
    library_dir: &Path,
    edit: SmartFolderEdit,
    token: WriteToken,
) -> Result<(), SmartFolderError> {
    resume(library_dir, token).await?;
    let pending = match edit {
        SmartFolderEdit::Create { folder } => {
            folder.validate()?;
            if list(library_dir)
                .await?
                .iter()
                .any(|saved| saved.id == folder.id)
            {
                return Err(SmartFolderError::Invalid);
            }
            Pending::Create { folder }
        }
        SmartFolderEdit::Delete { id } => {
            if !is_safe_id(&id) {
                return Err(SmartFolderError::Invalid);
            }
            Pending::Delete { id }
        }
        SmartFolderEdit::Save { folder } => {
            folder.validate()?;
            let mut folders = list(library_dir).await?;
            let saved = folders
                .iter_mut()
                .find(|saved| saved.id == folder.id)
                .ok_or(SmartFolderError::NotFound)?;
            *saved = folder;
            return write(library_dir, &folders, token).await;
        }
    };
    // Refuse before recording anything if either store cannot be read.
    list(library_dir).await?;
    Pins::read(library_dir).await?;
    crate::fs::write_atomic_async(
        library::smart_folder_journal_path(library_dir),
        serde_json::to_vec(&pending)?,
        token,
    )
    .await?;
    resume(library_dir, token).await
}

/// Finish a recorded creation or removal. Each step is safe to repeat.
pub(crate) async fn resume(library_dir: &Path, token: WriteToken) -> Result<(), SmartFolderError> {
    let journal = library::smart_folder_journal_path(library_dir);
    let bytes = match tokio::fs::read(&journal).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_slice(&bytes)? {
        Pending::Create { folder } => {
            folder.validate()?;
            let target = PinTarget::SmartFolder {
                id: folder.id.clone(),
            };
            let mut folders = list(library_dir).await?;
            if !folders.iter().any(|saved| saved.id == folder.id) {
                folders.push(folder);
                write(library_dir, &folders, token).await?;
            }
            Pins::set(library_dir, target, true, None, token).await?;
        }
        Pending::Delete { id } => {
            let target = PinTarget::SmartFolder { id: id.clone() };
            Pins::set(library_dir, target, false, None, token).await?;
            let mut folders = list(library_dir).await?;
            let count = folders.len();
            folders.retain(|folder| folder.id != id);
            if folders.len() != count {
                write(library_dir, &folders, token).await?;
            }
        }
    }
    token.ensure_owned()?;
    tokio::fs::remove_file(journal).await?;
    Ok(())
}

async fn write(
    library_dir: &Path,
    folders: &[SmartFolder],
    token: WriteToken,
) -> Result<(), SmartFolderError> {
    let bytes = serde_json::to_vec_pretty(folders)?;
    if bytes.len() as u64 > MAX_STORE_BYTES {
        return Err(SmartFolderError::Invalid);
    }
    crate::fs::write_atomic_async(library::smart_folders_path(library_dir), bytes, token).await?;
    Ok(())
}

/// Refuse a change whose affected folders differ from the ones the user was shown.
pub async fn require_impact(
    library_dir: &Path,
    topic_id: Option<&str>,
    tag_id: Option<&str>,
    expected: &[String],
) -> Result<(), SmartFolderError> {
    let affected = list_referencing(library_dir, topic_id, tag_id).await?;
    let affected: HashSet<&str> = affected.iter().map(|folder| folder.id.as_str()).collect();
    let expected: HashSet<&str> = expected.iter().map(String::as_str).collect();
    if affected != expected {
        return Err(SmartFolderError::ImpactChanged);
    }
    Ok(())
}

/// Lookup preserves both available and unavailable saved identities.
pub async fn list_referencing(
    library_dir: &Path,
    topic_id: Option<&str>,
    tag_id: Option<&str>,
) -> Result<Vec<SmartFolder>, SmartFolderError> {
    Ok(list(library_dir)
        .await?
        .into_iter()
        .filter(|folder| {
            topic_id.is_some_and(|id| {
                folder
                    .criteria
                    .topic_ids
                    .iter()
                    .any(|candidate| candidate == id)
            }) || tag_id.is_some_and(|id| {
                folder
                    .criteria
                    .tag_ids
                    .iter()
                    .any(|candidate| candidate == id)
            })
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    unread_count: usize,
    entities: Vec<Match>,
    topic_names: HashMap<String, String>,
    tag_names: HashMap<String, String>,
}

#[derive(Serialize)]
struct Match {
    #[serde(flatten)]
    entity: ListEntity,
    effective_at: Option<DateTime<Utc>>,
}

pub async fn read(library_dir: &Path, id: &str) -> Result<SmartFolder, SmartFolderError> {
    list(library_dir)
        .await?
        .into_iter()
        .find(|folder| folder.id == id)
        .ok_or(SmartFolderError::NotFound)
}

impl SmartFolder {
    pub fn has_topic_criteria(&self) -> bool {
        !self.criteria.topic_ids.is_empty()
    }
}

pub async fn evaluate(
    library_dir: &Path,
    folder: SmartFolder,
    include_entities: bool,
    writer: Option<&LibraryWriter>,
) -> Result<Evaluation, SmartFolderError> {
    let criteria = folder.criteria;
    let now = Utc::now();
    let bounds = criteria
        .date_range
        .as_ref()
        .map(|range| range.bounds(now, &Local))
        .transpose()?;

    let mut missing_topics = Vec::new();
    let mut missing_tags = Vec::new();
    let mut result = Evaluation {
        unread_count: 0,
        entities: Vec::new(),
        topic_names: HashMap::new(),
        tag_names: HashMap::new(),
    };

    for id in &criteria.topic_ids {
        match crate::persistence::topics::read_topic_with_writer(library_dir, id, writer).await {
            Ok(topic) => {
                result.topic_names.insert(id.clone(), topic.title);
            }
            Err(TopicsError::NotFound) => missing_topics.push(id.clone()),
            Err(error) => return Err(error.into()),
        }
    }
    let registry = if criteria.tag_ids.is_empty() {
        Tags::default()
    } else {
        Tags::read(library_dir).await?
    };
    let visible = registry.snapshot();
    for id in &criteria.tag_ids {
        if let Some(tag) = visible
            .tags
            .iter()
            .find(|tag| &tag.id == id && !visible.deleting.contains(id))
        {
            result.tag_names.insert(id.clone(), tag.name.clone());
        } else {
            missing_tags.push(id.clone());
        }
    }
    if !missing_topics.is_empty() || !missing_tags.is_empty() {
        return Err(SmartFolderError::MissingCriteria {
            topic_ids: missing_topics,
            tag_ids: missing_tags,
        });
    }

    if !include_entities && matches!(criteria.read_status, Some(ReadStatus::Read)) {
        return Ok(result);
    }

    let mut members: Option<HashSet<(Option<String>, String)>> = None;
    for id in result.topic_names.keys() {
        let rows = list_topic_entities_with_writer(
            library_dir,
            id,
            EntityFilter::All,
            EntitySort::Timestamp,
            writer,
        )
        .await?;
        let current: HashSet<_> = rows
            .into_iter()
            .map(|row| (row.reference, row.id))
            .collect();
        if let Some(members) = &mut members {
            members.retain(|key| current.contains(key));
        } else {
            members = Some(current);
        }
        if members.as_ref().is_some_and(HashSet::is_empty) {
            return Ok(result);
        }
    }

    let pdfs = match criteria.document_type {
        Some(_) => crate::persistence::pdfs::list_stored_stems(library_dir).await?,
        None => HashSet::new(),
    };
    let resolver = registry.resolver();
    let outcome = walk::for_each_entry(
        library_dir,
        &|mut markdown| {
            let annotations = std::mem::take(&mut markdown.fm.annotations);
            (crate::md::md_to_entry(markdown), annotations)
        },
        |(entry, annotations)| {
            let effective_at = domain::effective_at(&entry);
            let accepted = criteria.matches(
                entry.is_unread,
                entry.color.as_deref(),
                effective_at,
                bounds,
            ) && members
                .as_ref()
                .is_none_or(|members| members.contains(&(None, entry.id.clone())))
                && match criteria.document_type {
                    None => true,
                    Some(kind) => {
                        let stem = crate::util::normalize_url(&entry.url)
                            .ok()
                            .map(|url| crate::util::url_hash12(&url));
                        let is_pdf = stem.is_some_and(|stem| pdfs.contains(&stem));
                        is_pdf == (kind == DocumentType::Pdf)
                    }
                }
                && resolver
                    .matches_all(entry.tags.as_deref().unwrap_or_default(), &criteria.tag_ids);
            if accepted {
                result.unread_count += usize::from(entry.is_unread);
                if include_entities {
                    result.entities.push(Match {
                        effective_at,
                        entity: ListEntity {
                            id: entry.id.clone(),
                            title: entry.title,
                            created_at: entry.created_at,
                            url: entry.url.clone(),
                            is_unread: entry.is_unread,
                            is_pinned: false,
                            reference: None,
                            color: entry.color,
                        },
                    });
                }
            }
            if include_entities && criteria.document_type != Some(DocumentType::Pdf) {
                for annotation in annotations {
                    let effective_at = domain::effective_at(&annotation);
                    if criteria.matches(false, Some(&annotation.color), effective_at, bounds)
                        && members.as_ref().is_none_or(|members| {
                            members.contains(&(Some(entry.id.clone()), annotation.id.clone()))
                        })
                        && resolver.matches_all(&annotation.tags, &criteria.tag_ids)
                    {
                        result.entities.push(Match {
                            effective_at,
                            entity: ListEntity {
                                id: annotation.id,
                                title: annotation.title,
                                created_at: annotation.created_at,
                                url: entry.url.clone(),
                                is_unread: false,
                                is_pinned: false,
                                reference: Some(entry.id.clone()),
                                color: Some(annotation.color),
                            },
                        });
                    }
                }
            }
        },
        None,
    )
    .await;

    if matches!(outcome, WalkOutcome::Unreadable) {
        return Err(SmartFolderError::Incomplete);
    }
    result.entities.sort_unstable_by(|a, b| {
        b.effective_at
            .cmp(&a.effective_at)
            .then_with(|| a.entity.id.cmp(&b.entity.id))
    });
    Ok(result)
}

impl Criteria {
    fn matches(
        &self,
        unread: bool,
        color: Option<&str>,
        date: Option<DateTime<Utc>>,
        bounds: Option<Bounds>,
    ) -> bool {
        self.read_status
            .is_none_or(|status| unread == matches!(status, ReadStatus::Unread))
            && (self.colors.is_empty()
                || color
                    .is_some_and(|color| self.colors.iter().any(|candidate| candidate == color)))
            && bounds
                .is_none_or(|(first, end)| date.is_some_and(|date| first <= date && date < end))
    }
}

#[cfg(test)]
mod tests;
