//! Library-local saved criteria and their evaluation in LanceDB.

use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{
    collections::{HashMap, HashSet},
    io::{self, ErrorKind},
    path::Path,
};
use tokio::io::AsyncReadExt;

use crate::{
    embeddings::{EmbeddingsDb, EmbeddingsError, EntityCriteria, TagMatch},
    favorites::{FavoriteTarget, Favorites, FavoritesError},
    html_text::escape_text,
    library,
    library_writer::{LibraryWriter, WriteToken},
    persistence::{entries::is_safe_id, topics::TopicsError},
    tags::{TagSelection, Tags, TagsError},
    types::ListEntity,
};

const MAX_STORE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmartFolder {
    id: String,
    name: String,
    #[cfg_attr(feature = "typescript", ts(inline))]
    criteria: Criteria,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Criteria {
    topic_ids: Vec<String>,
    tag_ids: Vec<String>,
    /// Whether a member must be in every selected Topic or in at least one. Missing
    /// in folders saved before 0.30, where it reads as every Topic.
    #[cfg_attr(feature = "typescript", ts(inline))]
    topic_match: Match,
    /// Whether a member must have every selected Tag or at least one.
    #[cfg_attr(feature = "typescript", ts(inline))]
    tag_match: Match,
    #[cfg_attr(feature = "typescript", ts(inline))]
    read_status: Option<ReadStatus>,
    colors: Vec<String>,
    // Retired in 0.29. A library upgrade removes them; until then a saved value
    // still reads, is ignored, and is left out of the next write.
    #[serde(
        rename = "documentType",
        deserialize_with = "retired",
        skip_serializing
    )]
    #[cfg_attr(feature = "typescript", ts(skip))]
    document_type: bool,
    #[serde(rename = "dateRange", deserialize_with = "retired", skip_serializing)]
    #[cfg_attr(feature = "typescript", ts(skip))]
    date_range: bool,
}

/// Whether a retired criterion was saved, with any value including `null`.
fn retired<'de, D: serde::Deserializer<'de>>(value: D) -> Result<bool, D::Error> {
    IgnoredAny::deserialize(value)?;
    Ok(true)
}

impl Criteria {
    fn has_retired(&self) -> bool {
        self.document_type || self.date_range
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
enum Match {
    #[default]
    All,
    Any,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
enum ReadStatus {
    Read,
    Unread,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum SmartFolderEdit {
    /// Save a new definition, then add its favorite at the root.
    Create { folder: SmartFolder },
    /// Replace the name and criteria of an existing definition.
    Save { folder: SmartFolder },
    /// Remove the favorite, then the definition.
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
    Favorites(#[from] FavoritesError),
    #[error("unavailable Smart Folder criteria (Topic IDs: {topic_ids:?}, Tag IDs: {tag_ids:?})")]
    MissingCriteria {
        topic_ids: Vec<String>,
        tag_ids: Vec<String>,
    },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Topic(#[from] TopicsError),
    #[error(transparent)]
    Tags(#[from] TagsError),
    #[error(transparent)]
    Embeddings(#[from] EmbeddingsError),
}

impl SmartFolderError {
    crate::error_codes! {
        pub(crate),
        Self::Invalid => "smart-folder:invalid",
        Self::NotFound => "smart-folder:not-found",
        Self::ImpactChanged => "smart-folder:impact-changed",
        Self::MissingCriteria { .. } => "smart-folder:missing-criteria",
        _ => "smart-folder:unavailable",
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
        Ok(())
    }
}

impl SmartFolder {
    /// Save the Tags that the criteria select and drop IDs that cannot be used, so
    /// that a save cannot restore an identity retired after its dialog opened.
    async fn keep_usable_tags(&mut self, library_dir: &Path) -> Result<(), SmartFolderError> {
        if self.criteria.tag_ids.is_empty() {
            return Ok(());
        }
        let visible = Tags::read(library_dir).await?.snapshot();
        let mut seen = HashSet::new();
        self.criteria.tag_ids = std::mem::take(&mut self.criteria.tag_ids)
            .iter()
            .filter_map(|id| visible.selected(id))
            .filter(|tag| seen.insert(&tag.id))
            .map(|tag| tag.id.clone())
            .collect();
        Ok(())
    }
}

pub async fn list(library_dir: &Path) -> Result<Vec<SmartFolder>, SmartFolderError> {
    let path = library::smart_folders_path(library_dir);
    match crate::fs::symlink_metadata_async(&path).await {
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_STORE_BYTES => {}
        Ok(_) => return Err(SmartFolderError::Invalid),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut bytes = Vec::new();
    crate::fs::open_async(path)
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
        SmartFolderEdit::Create { mut folder } => {
            folder.validate()?;
            folder.keep_usable_tags(library_dir).await?;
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
        SmartFolderEdit::Save { mut folder } => {
            folder.validate()?;
            folder.keep_usable_tags(library_dir).await?;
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
    Favorites::read(library_dir).await?;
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
    let bytes = match crate::fs::read_async(&journal).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_slice(&bytes)? {
        Pending::Create { folder } => {
            folder.validate()?;
            let target = FavoriteTarget::SmartFolder {
                id: folder.id.clone(),
            };
            let mut folders = list(library_dir).await?;
            if !folders.iter().any(|saved| saved.id == folder.id) {
                folders.push(folder);
                write(library_dir, &folders, token).await?;
            }
            Favorites::set(library_dir, target, true, None, token).await?;
        }
        Pending::Delete { id } => {
            let target = FavoriteTarget::SmartFolder { id: id.clone() };
            Favorites::set(library_dir, target, false, None, token).await?;
            let mut folders = list(library_dir).await?;
            let count = folders.len();
            folders.retain(|folder| folder.id != id);
            if folders.len() != count {
                write(library_dir, &folders, token).await?;
            }
        }
    }
    token.ensure_owned()?;
    crate::fs::remove_file_async(journal).await?;
    Ok(())
}

/// The last step of deleting or merging a Tag, run before its definition is retired.
/// Deleting removes `losing` from each folder's Tag criteria. Merging replaces it
/// with `survivor`, once, in the position the losing Tag held. The transition
/// record survives until its retirement, so an interrupted run repeats this step.
pub(crate) async fn retire_tag(
    library_dir: &Path,
    losing: &str,
    survivor: Option<&str>,
    token: WriteToken,
) -> Result<(), SmartFolderError> {
    // A recorded creation can still add a folder that references the Tag.
    resume(library_dir, token).await?;
    let mut folders = list(library_dir).await?;
    let mut changed = false;
    for folder in &mut folders {
        let ids = &mut folder.criteria.tag_ids;
        let Some(position) = ids.iter().position(|id| id == losing) else {
            continue;
        };
        changed = true;
        ids.remove(position);
        if let Some(survivor) = survivor.filter(|survivor| !ids.iter().any(|id| id == survivor)) {
            ids.insert(position, survivor.to_owned());
        }
    }
    if changed {
        write(library_dir, &folders, token).await?;
    }
    Ok(())
}

async fn write(
    library_dir: &Path,
    folders: &[SmartFolder],
    token: WriteToken,
) -> Result<(), SmartFolderError> {
    let bytes = render(folders)?;
    crate::fs::write_atomic_async(library::smart_folders_path(library_dir), bytes, token).await?;
    Ok(())
}

fn render(folders: &[SmartFolder]) -> Result<Vec<u8>, SmartFolderError> {
    let bytes = serde_json::to_vec_pretty(folders)?;
    if bytes.len() as u64 > MAX_STORE_BYTES {
        return Err(SmartFolderError::Invalid);
    }
    Ok(bytes)
}

/// The store without retired criteria, for the 0.29 library upgrade to write, or `None`
/// when no folder has one.
pub(crate) async fn without_retired_criteria(
    library_dir: &Path,
) -> Result<Option<Vec<u8>>, SmartFolderError> {
    let folders = list(library_dir).await?;
    if !folders.iter().any(|folder| folder.criteria.has_retired()) {
        return Ok(None);
    }
    render(&folders).map(Some)
}

/// The stores that the 0.37 upgrade writes, with each path. Only those with a name to escape.
pub(crate) async fn with_escaped_names(
    library_dir: &Path,
) -> Result<Vec<(std::path::PathBuf, Vec<u8>)>, SmartFolderError> {
    let escape = |folder: &mut SmartFolder| {
        let name = escape_text(&folder.name);
        let changed = name != folder.name;
        folder.name = name;
        changed
    };
    let mut stores = Vec::new();
    let mut folders = list(library_dir).await?;
    if folders
        .iter_mut()
        .filter_map(|f| escape(f).then_some(()))
        .count()
        > 0
    {
        stores.push((library::smart_folders_path(library_dir), render(&folders)?));
    }
    // A creation that was interrupted is finished when the library opens again.
    let journal = library::smart_folder_journal_path(library_dir);
    match crate::fs::read_async(&journal).await {
        Ok(bytes) => {
            if let Pending::Create { mut folder } = serde_json::from_slice(&bytes)?
                && escape(&mut folder)
            {
                stores.push((journal, serde_json::to_vec(&Pending::Create { folder })?));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(stores)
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
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(rename = "SmartFolderEvaluation"))]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    /// @minimum 0
    /// @format int
    entry_count: usize,
    /// @minimum 0
    /// @format int
    unread_count: usize,
    /// @minimum 0
    /// @format int
    saved_count: usize,
    #[cfg_attr(
        feature = "typescript",
        ts(as = "Vec<crate::types::ListEntityPayload<'static>>")
    )]
    entities: Vec<ListEntity>,
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, string>"))]
    topic_names: HashMap<String, String>,
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, string>"))]
    tag_names: HashMap<String, String>,
}

#[cfg(feature = "typescript")]
impl Evaluation {
    /// An evaluation of the given entities, for the generated UI samples.
    pub fn sample(entities: Vec<ListEntity>) -> Self {
        Self {
            entry_count: 3,
            unread_count: 2,
            saved_count: 1,
            entities,
            topic_names: HashMap::from([("topic".into(), "Topic".into())]),
            tag_names: HashMap::new(),
        }
    }
}

impl Evaluation {
    pub(crate) fn entities(&self) -> &[ListEntity] {
        &self.entities
    }
}

impl SmartFolder {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
}

pub async fn read(library_dir: &Path, id: &str) -> Result<SmartFolder, SmartFolderError> {
    list(library_dir)
        .await?
        .into_iter()
        .find(|folder| folder.id == id)
        .ok_or(SmartFolderError::NotFound)
}

pub async fn evaluate(
    library_dir: &Path,
    folder: SmartFolder,
    include_entities: bool,
    writer: Option<&LibraryWriter>,
    db: &EmbeddingsDb,
) -> Result<Evaluation, SmartFolderError> {
    evaluate_within(library_dir, folder, include_entities, writer, db, None).await
}

/// The query that a folder's criteria select, with the names of their Topics and Tags.
pub(crate) struct ResolvedCriteria {
    pub(crate) matching: EntityCriteria,
    topic_names: HashMap<String, String>,
    tag_names: HashMap<String, String>,
}

/// Refuses a folder with a Topic or Tag that cannot be used.
pub(crate) async fn resolve_criteria(
    library_dir: &Path,
    folder: SmartFolder,
    writer: Option<&LibraryWriter>,
) -> Result<ResolvedCriteria, SmartFolderError> {
    let criteria = folder.criteria;
    let mut missing_topics = Vec::new();
    let mut missing_tags = Vec::new();
    let mut topic_names = HashMap::new();

    for id in &criteria.topic_ids {
        match crate::persistence::topics::read_topic_with_writer(library_dir, id, writer).await {
            Ok(topic) => {
                topic_names.insert(id.clone(), topic.title);
            }
            Err(TopicsError::NotFound) => missing_topics.push(id.clone()),
            Err(error) => return Err(error.into()),
        }
    }
    let tags = if criteria.tag_ids.is_empty() {
        TagSelection::default()
    } else {
        match Tags::read(library_dir)
            .await?
            .snapshot()
            .select(&criteria.tag_ids)
        {
            Ok(selection) => selection,
            Err(unusable) => {
                missing_tags = unusable;
                TagSelection::default()
            }
        }
    };
    if !missing_topics.is_empty() || !missing_tags.is_empty() {
        return Err(SmartFolderError::MissingCriteria {
            topic_ids: missing_topics,
            tag_ids: missing_tags,
        });
    }

    let matching = EntityCriteria {
        tag_groups: tags.groups,
        tag_match: match criteria.tag_match {
            Match::All => TagMatch::All,
            Match::Any => TagMatch::Any,
        },
        is_unread: criteria
            .read_status
            .map(|status| matches!(status, ReadStatus::Unread)),
        colors: criteria.colors,
        topic_ids: topic_names.keys().cloned().collect(),
        topic_match: match criteria.topic_match {
            Match::All => TagMatch::All,
            Match::Any => TagMatch::Any,
        },
        text: String::new(),
        within: None,
    };
    Ok(ResolvedCriteria {
        matching,
        topic_names,
        tag_names: tags.names,
    })
}

/// [`evaluate`], extending the `context` query when there is one.
pub(crate) async fn evaluate_within(
    library_dir: &Path,
    folder: SmartFolder,
    include_entities: bool,
    writer: Option<&LibraryWriter>,
    db: &EmbeddingsDb,
    context: Option<&EntityCriteria>,
) -> Result<Evaluation, SmartFolderError> {
    let mut resolved = resolve_criteria(library_dir, folder, writer).await?;
    resolved.matching.within = context.cloned().map(Box::new);
    let matching = resolved.matching;
    let mut result = Evaluation {
        entry_count: 0,
        unread_count: 0,
        saved_count: 0,
        entities: Vec::new(),
        topic_names: resolved.topic_names,
        tag_names: resolved.tag_names,
    };
    // Each row records the Topics it belongs to, so Topics are criteria like Tags.
    (result.entry_count, result.unread_count, result.saved_count) =
        db.count_matching(&matching).await?;
    if include_entities {
        result.entities = db.list_matching(&matching).await?;
    }
    // Rows come in no fixed order, so order equal dates by id first.
    result.entities.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    crate::query::filter::sort_entities(&mut result.entities);
    Ok(result)
}

#[cfg(test)]
mod tests;
