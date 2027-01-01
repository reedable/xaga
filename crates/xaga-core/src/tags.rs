//! Library tag definitions and resumable file/index transition records.
use crate::html_text::{escape_text, html_to_text};
use noyalib::{ParserConfig, policy::DenyAnchors};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

pub(crate) mod conversion;
pub(crate) mod merge;
pub use merge::MergeImpact;
pub(crate) mod rename;

const MAX_STORE_BYTES: usize = 12 * 1024 * 1024;

fn parser() -> ParserConfig {
    // Anchors are denied, so scalar/node budgets can follow the bounded input
    // instead of imposing the strict preset's unrelated 1,024-definition limit.
    ParserConfig::strict()
        .max_document_length(MAX_STORE_BYTES)
        .max_total_scalar_bytes(MAX_STORE_BYTES)
        .max_sequence_length(MAX_STORE_BYTES)
        .max_nodes(MAX_STORE_BYTES)
        .max_events(MAX_STORE_BYTES * 2)
        .with_policy(DenyAnchors)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Tag {
    /// @format uuid-v4
    pub id: String,
    /// @minLength 1
    pub name: String,
}

impl Tag {
    /// The name as the user sees it.
    pub fn name_text(&self) -> String {
        html_to_text(&self.name)
    }
}

/// A dispatcher persists the pending batch before writes, retries it after a
/// crash, and advances the ordered Entry-ID cursor only after the batch commits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Progress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<String>,
    #[serde(default)]
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Transition {
    Rename {
        #[serde(default)]
        revision: u64,
        id: String,
        old_name: String,
        files: Progress,
    },
    Merge {
        #[serde(default)]
        revision: u64,
        source_id: String,
        destination_id: String,
        survivor_id: String,
        destination_name: String,
        files: Progress,
        index: Progress,
    },
    Delete {
        #[serde(default)]
        revision: u64,
        id: String,
        files: Progress,
        index: Progress,
    },
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    pub tags: Vec<Tag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) transitions: Vec<Transition>,
}
/// Committed merge identity mapping, also used to preserve UI selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TagMerge {
    /// @format uuid-v4
    pub source_id: String,
    /// @format uuid-v4
    pub destination_id: String,
    /// @format uuid-v4
    pub survivor_id: String,
    pub destination_name: String,
}
impl TagMerge {
    pub(crate) fn losing_id(&self) -> &str {
        if self.source_id == self.survivor_id {
            &self.destination_id
        } else {
            &self.source_id
        }
    }
}

/// Current visible definitions and identities with unfinished transition work.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TagSnapshot {
    pub tags: Vec<Tag>,
    /// @elementFormat uuid-v4
    pub renaming: Vec<String>,
    /// @elementFormat uuid-v4
    #[serde(default)]
    pub deleting: Vec<String>,
    #[serde(default)]
    pub merging: Vec<TagMerge>,
}
/// The Tags that a selection of Tag IDs resolves to.
#[derive(Debug, Default)]
pub(crate) struct TagSelection {
    /// The IDs an assignment can carry for each selected Tag, once per Tag.
    pub(crate) groups: Vec<Vec<String>>,
    /// The current name of the Tag that each selected ID resolves to.
    pub(crate) names: HashMap<String, String>,
}
impl TagSnapshot {
    /// The Tag that `id` selects, or `None` when it is being deleted or is not in the
    /// registry. While a merge is unfinished, its losing ID selects the survivor.
    pub fn selected(&self, id: &str) -> Option<&Tag> {
        let id = self
            .merging
            .iter()
            .find(|merge| merge.losing_id() == id)
            .map_or(id, |merge| &merge.survivor_id);
        self.tags
            .iter()
            .find(|tag| tag.id == id && !self.deleting.contains(&tag.id))
    }

    /// Resolves a selection, or returns the IDs that cannot be used. The survivor of an
    /// unfinished merge matches both merging IDs, because rows can still carry either.
    pub(crate) fn select(&self, ids: &[String]) -> Result<TagSelection, Vec<String>> {
        let mut selection = TagSelection::default();
        let mut selected = HashSet::new();
        let mut unusable = Vec::new();
        for id in ids {
            let Some(tag) = self.selected(id) else {
                unusable.push(id.clone());
                continue;
            };
            selection.names.insert(id.clone(), tag.name.clone());
            if selected.insert(&tag.id) {
                selection.groups.push(
                    self.merging
                        .iter()
                        .find(|merge| merge.survivor_id == tag.id)
                        .map_or_else(
                            || vec![tag.id.clone()],
                            |merge| vec![merge.source_id.clone(), merge.destination_id.clone()],
                        ),
                );
            }
        }
        if unusable.is_empty() {
            Ok(selection)
        } else {
            Err(unusable)
        }
    }

    /// The survivor for each ID of a Tag being merged, to count both under one Tag.
    pub(crate) fn survivors(&self) -> HashMap<String, String> {
        self.merging
            .iter()
            .flat_map(|merge| {
                [&merge.source_id, &merge.destination_id]
                    .map(|id| (id.clone(), merge.survivor_id.clone()))
            })
            .collect()
    }
}
impl Tags {
    pub fn snapshot(&self) -> TagSnapshot {
        let merging: Vec<_> = self
            .transitions
            .iter()
            .filter_map(|t| match t {
                Transition::Merge {
                    source_id,
                    destination_id,
                    survivor_id,
                    destination_name,
                    ..
                } => Some(TagMerge {
                    source_id: source_id.clone(),
                    destination_id: destination_id.clone(),
                    survivor_id: survivor_id.clone(),
                    destination_name: destination_name.clone(),
                }),
                _ => None,
            })
            .collect();
        let tags = self
            .tags
            .iter()
            .filter_map(|tag| {
                if merging.iter().any(|merge| merge.losing_id() == tag.id) {
                    return None;
                }
                let mut tag = tag.clone();
                if let Some(merge) = merging.iter().find(|merge| merge.survivor_id == tag.id) {
                    tag.name = merge.destination_name.clone();
                }
                Some(tag)
            })
            .collect();
        TagSnapshot {
            tags,
            merging,
            deleting: self
                .transitions
                .iter()
                .filter_map(|t| match t {
                    Transition::Delete { id, .. } => Some(id.clone()),
                    _ => None,
                })
                .collect(),
            renaming: self
                .transitions
                .iter()
                .filter_map(|t| {
                    if let Transition::Rename { id, .. } = t {
                        Some(id.clone())
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
}

/// A committed single-tag assignment change, shared with indexing and the UI.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EntryTagChange {
    pub entry_id: String,
    /// @format uuid-v4
    pub tag_id: String,
    pub assigned: bool,
}

/// Resolved assignments carried separately from readable source labels.
pub(crate) type AnnotationTagIds = HashMap<String, Vec<String>>;

/// A committed assignment on one annotation in its parent Entry file.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AnnotationTagChange {
    pub entry_id: String,
    pub annotation_id: String,
    /// @format uuid-v4
    pub tag_id: String,
    pub assigned: bool,
}

/// The committed lookup/creation result used by the command's notification.
#[derive(Debug)]
pub struct TagCreation {
    pub tag: Tag,
    pub created: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum TagsError {
    #[error("tag name already exists")]
    Collision,
    #[error("tag has an active transition")]
    Busy,
    #[error("stale tag transition checkpoint")]
    Stale,
    #[error("empty tag name")]
    InvalidName,
    #[error("tag is being deleted")]
    Deleting,
    #[error("the effects of the confirmed change are different now")]
    ImpactChanged,
    #[error("tag store IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid tag store: {0}")]
    Invalid(String),
}
impl TagsError {
    crate::error_codes! {
        pub,
        Self::Collision => "tags:collision",
        Self::Busy => "tags:busy",
        Self::Stale => "tags:stale",
        Self::InvalidName => "tags:invalid-name",
        Self::Deleting => "tags:deleting",
        Self::ImpactChanged => "tags:impact-changed",
        _ => "tags:invalid-store",
    }
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            Self::Collision => "A tag already uses this name.",
            Self::ImpactChanged => {
                "The effects of this change are different now. Review them again."
            }
            Self::Busy => "This tag has an unfinished operation.",
            Self::Stale => "Tag progress changed; retry the operation.",
            Self::InvalidName => "Enter a tag name.",
            Self::Deleting => "This tag is being deleted.",
            _ => "Couldn't read or save tags.",
        }
    }
}
fn invalid(message: &str) -> TagsError {
    TagsError::Invalid(message.into())
}
/// What names are compared by: their text, in lowercase.
fn key(name: &str) -> String {
    let name = as_html(name);
    if name.contains('&') {
        html_to_text(&name).to_lowercase()
    } else {
        name.to_lowercase()
    }
}
/// A name as Xaga saves it. Another editor can write `<` in a file as it is, and in a name
/// that is always text.
fn as_html(name: &str) -> String {
    name.trim().replace('<', "&lt;")
}
fn valid_name(name: &str) -> Result<(), TagsError> {
    if name.trim().is_empty() {
        Err(invalid("empty tag name"))
    } else {
        Ok(())
    }
}
impl Progress {
    fn validate(&self) -> Result<(), TagsError> {
        if self.pending.len() > 1024 || (self.complete && !self.pending.is_empty()) {
            return Err(invalid("invalid or oversized checkpoint"));
        }
        let mut seen = HashSet::new();
        for id in self.pending.iter().chain(self.after.iter()) {
            if !crate::persistence::entries::is_safe_id(id) {
                return Err(invalid("unsafe checkpoint ID"));
            }
        }
        for id in &self.pending {
            if !seen.insert(id) {
                return Err(invalid("duplicate pending ID"));
            }
        }
        Ok(())
    }
}
impl Tags {
    pub async fn read(dir: &Path) -> Result<Self, TagsError> {
        use tokio::io::AsyncReadExt;
        let path = crate::library::tags_path(dir);
        match crate::fs::symlink_metadata_async(&path).await {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
            Ok(m) if !m.file_type().is_file() => {
                return Err(invalid("expected a regular tag store"));
            }
            _ => {}
        }
        let mut raw = Vec::new();
        crate::fs::open_async(path)
            .await?
            .take((MAX_STORE_BYTES + 1) as u64)
            .read_to_end(&mut raw)
            .await?;
        if raw.len() > MAX_STORE_BYTES {
            return Err(invalid("tag store exceeds 12 MiB"));
        }
        let raw = std::str::from_utf8(&raw).map_err(|_| invalid("non-UTF-8 tag store"))?;
        let store: Self = noyalib::from_str_with_config(raw, &parser())
            .map_err(|e| TagsError::Invalid(e.to_string()))?;
        store.validate()?;
        Ok(store)
    }
    pub(crate) fn serialize(&self) -> Result<String, TagsError> {
        self.validate()?;
        let raw = noyalib::to_string_with_config(
            self,
            &noyalib::SerializerConfig::new().block_scalars(false),
        )
        .map_err(|e| TagsError::Invalid(e.to_string()))?;
        if raw.len() > MAX_STORE_BYTES {
            return Err(invalid("tag store exceeds 12 MiB"));
        }
        Ok(raw)
    }
    fn validate(&self) -> Result<(), TagsError> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for tag in &self.tags {
            valid_name(&tag.name)?;
            let id = uuid::Uuid::parse_str(&tag.id).map_err(|_| invalid("invalid tag UUID"))?;
            if id.get_version_num() != 4
                || id.get_variant() != uuid::Variant::RFC4122
                || id.to_string() != tag.id
                || tag.name != tag.name.trim()
                || !ids.insert(&tag.id)
                || !names.insert(key(&tag.name))
            {
                return Err(invalid("invalid or duplicate tag definition"));
            }
        }
        let mut busy = HashSet::new();
        let mut aliases = HashSet::new();
        for transition in &self.transitions {
            for id in transition.ids() {
                if !ids.contains(id) || !busy.insert(id) {
                    return Err(invalid("missing or busy transition participant"));
                }
            }
            match transition {
                Transition::Rename {
                    id,
                    old_name,
                    files,
                    ..
                } => {
                    valid_name(old_name)?;
                    let old_key = key(old_name);
                    if self
                        .tags
                        .iter()
                        .any(|t| &t.id != id && key(&t.name) == old_key)
                        || !aliases.insert(old_key)
                    {
                        return Err(invalid("reserved rename name is owned by another tag"));
                    }
                    files.validate()?;
                }
                Transition::Merge {
                    source_id,
                    destination_id,
                    survivor_id,
                    destination_name,
                    files,
                    index,
                    ..
                } => {
                    if source_id == destination_id
                        || (survivor_id != source_id && survivor_id != destination_id)
                        || self.tag(destination_id)?.name != *destination_name
                    {
                        return Err(invalid("invalid merge participants"));
                    }
                    files.validate()?;
                    index.validate()?;
                }
                Transition::Delete { files, index, .. } => {
                    files.validate()?;
                    index.validate()?;
                }
            }
        }
        Ok(())
    }
    fn tag(&self, id: &str) -> Result<&Tag, TagsError> {
        self.tags
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| invalid("unknown tag ID"))
    }
    /// Build once per snapshot; label lookup does not scan the definition list.
    pub fn resolver(&self) -> TagResolver {
        let mut names: HashMap<String, Option<String>> = self
            .tags
            .iter()
            .map(|t| (key(&t.name), Some(t.id.clone())))
            .collect();
        for transition in &self.transitions {
            match transition {
                Transition::Rename { id, old_name, .. } => {
                    names.insert(key(old_name), Some(id.clone()));
                }
                Transition::Merge {
                    source_id,
                    destination_id,
                    survivor_id,
                    ..
                } => {
                    for id in [source_id, destination_id] {
                        if let Ok(t) = self.tag(id) {
                            names.insert(key(&t.name), Some(survivor_id.clone()));
                        }
                    }
                }
                Transition::Delete { id, .. } => {
                    if let Ok(t) = self.tag(id) {
                        names.insert(key(&t.name), None);
                    }
                }
            }
        }
        TagResolver {
            deleting_names: self
                .transitions
                .iter()
                .filter_map(|t| match t {
                    Transition::Delete { id, .. } => {
                        Some((id.clone(), self.tag(id).ok()?.name.clone()))
                    }
                    _ => None,
                })
                .collect(),
            ids: names.values().flatten().cloned().collect(),
            names,
        }
    }
    /// The store that the 0.37 upgrade writes, or `None` when no name needs escaping.
    pub(crate) fn with_escaped_names(mut self) -> Result<Option<String>, TagsError> {
        let before = self.clone();
        for tag in &mut self.tags {
            tag.name = escape_text(&tag.name);
        }
        for transition in &mut self.transitions {
            if let Transition::Rename { old_name: name, .. }
            | Transition::Merge {
                destination_name: name,
                ..
            } = transition
            {
                *name = escape_text(name);
            }
        }
        (self != before).then(|| self.serialize()).transpose()
    }
    /// Offline conversion holds the library lock for its entire scan.
    pub(crate) async fn write_upgrade(
        &self,
        dir: &Path,
        _lock: &crate::fs::FileLock,
    ) -> Result<(), TagsError> {
        let path = crate::library::tags_path(dir);
        let bytes = self.serialize()?.into_bytes();
        tokio::task::spawn_blocking(move || crate::fs::write_atomic(&path, &bytes))
            .await
            .map_err(std::io::Error::other)??;
        Ok(())
    }
    pub(crate) fn discover(&mut self, names: &[String]) -> Result<bool, TagsError> {
        for name in names {
            valid_name(name)?;
        }
        let mut resolver = self.resolver();
        let mut changed = false;
        for name in names {
            let comparison = key(name);
            if resolver.names.contains_key(&comparison) {
                continue;
            }
            let tag = Tag {
                id: uuid::Uuid::new_v4().to_string(),
                name: as_html(name),
            };
            resolver.names.insert(comparison, Some(tag.id.clone()));
            self.tags.push(tag);
            changed = true;
        }
        let observed: HashSet<_> = self.observation_ids(names).into_iter().collect();
        for transition in &mut self.transitions {
            if observed.contains(transition.ids()[0]) {
                let files = transition.files_mut();
                files.after = None;
                files.complete = false;
                if let Transition::Merge { index, .. } | Transition::Delete { index, .. } =
                    transition
                {
                    index.after = None;
                    index.complete = false;
                }
                *transition.revision_mut() = transition
                    .revision()
                    .checked_add(1)
                    .ok_or_else(|| invalid("transition revision exhausted"))?;
                changed = true;
            }
        }
        Ok(changed)
    }
    pub(crate) fn observation_ids(&self, names: &[String]) -> Vec<String> {
        self.transitions
            .iter()
            .filter(|t| match t {
                Transition::Rename { id, old_name, .. } => names
                    .iter()
                    .any(|n| key(n) == key(old_name) && n.trim() != self.tag(id).unwrap().name),
                Transition::Merge {
                    source_id,
                    destination_id,
                    destination_name,
                    ..
                } => names.iter().any(|n| {
                    (key(n) == key(&self.tag(source_id).unwrap().name)
                        || key(n) == key(&self.tag(destination_id).unwrap().name))
                        && n.trim() != destination_name
                }),
                Transition::Delete { id, .. } => names
                    .iter()
                    .any(|n| key(n) == key(&self.tag(id).unwrap().name)),
            })
            .map(|t| t.ids()[0].clone())
            .collect()
    }
    pub(crate) async fn create_write(
        dir: &Path,
        name: &str,
        token: crate::library_writer::WriteToken,
    ) -> Result<TagCreation, TagsError> {
        valid_name(name).map_err(|_| TagsError::InvalidName)?;
        let mut store = Self::read(dir).await?;
        if let Some(existing) = store.resolver().names.get(&key(name)) {
            let id = existing.as_deref().ok_or(TagsError::Deleting)?;
            let (id, name) = store.assignment(id)?;
            return Ok(TagCreation {
                tag: Tag { id, name },
                created: false,
            });
        }
        store.discover(&[name.to_owned()])?;
        let tag = store.tags.last().unwrap().clone();
        crate::fs::write_atomic_async(
            crate::library::tags_path(dir),
            store.serialize()?.into_bytes(),
            token,
        )
        .await?;
        Ok(TagCreation { tag, created: true })
    }

    /// Source-aware discovery retains deleting/non-destination labels as pending file work.
    pub(crate) async fn discover_entry_write(
        dir: &Path,
        entry: &str,
        names: &[String],
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, TagsError> {
        Self::discover_write_inner(dir, Some(entry), names, token).await
    }

    #[cfg(test)]
    pub(crate) async fn discover_write(
        dir: &Path,
        names: &[String],
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, TagsError> {
        Self::discover_write_inner(dir, None, names, token).await
    }

    async fn discover_write_inner(
        dir: &Path,
        entry: Option<&str>,
        names: &[String],
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, TagsError> {
        let mut store = Self::read(dir).await?;
        let observed = store.observation_ids(names);
        let mut changed = store.discover(names)?;
        if let Some(entry) = entry {
            for transition in &mut store.transitions {
                if let Transition::Delete { id, files, .. }
                | Transition::Merge {
                    source_id: id,
                    files,
                    ..
                } = transition
                {
                    if observed.contains(id) && !files.pending.iter().any(|id| id == entry) {
                        if files.pending.len() == 1024 {
                            return Err(TagsError::Busy);
                        }
                        files.pending.push(entry.into());
                        changed = true;
                    }
                }
            }
        }
        if changed {
            crate::fs::write_atomic_async(
                crate::library::tags_path(dir),
                store.serialize()?.into_bytes(),
                token,
            )
            .await?;
        }
        Ok(store)
    }
}
impl Transition {
    fn ids(&self) -> Vec<&String> {
        match self {
            Self::Rename { id, .. } | Self::Delete { id, .. } => vec![id],
            Self::Merge {
                source_id,
                destination_id,
                ..
            } => vec![source_id, destination_id],
        }
    }
}
#[derive(Debug, Clone, Default)]
pub struct TagResolver {
    names: HashMap<String, Option<String>>,
    ids: HashSet<String>,
    deleting_names: HashMap<String, String>,
}
impl TagResolver {
    /// The Tag ID that `label` names. The outer `None` means that no Tag has the name,
    /// and the inner one that the Tag is being deleted.
    pub(crate) fn lookup(&self, label: &str) -> Option<Option<&str>> {
        self.names.get(&key(label)).map(Option::as_deref)
    }

    pub(crate) fn matches_all(&self, labels: &[String], selected: &[String]) -> bool {
        if selected.is_empty() {
            return true;
        }
        let assigned: HashSet<_> = labels
            .iter()
            .filter_map(|label| self.names.get(&key(label)).and_then(Option::as_ref))
            .collect();
        selected.iter().all(|id| assigned.contains(id))
    }

    fn registered_ids(&self, names: &[String]) -> crate::domain::TagValues {
        let mut seen = HashSet::new();
        let ids = names
            .iter()
            .filter_map(|name| {
                let label = key(name);
                match self.names.get(&label)? {
                    Some(id) => Some(id),
                    None => self
                        .deleting_names
                        .iter()
                        .find_map(|(id, current)| (key(current) == label).then_some(id)),
                }
            })
            .filter(|id| seen.insert(*id))
            .cloned()
            .collect();
        crate::domain::TagValues::Known(ids)
    }

    pub fn resolve(&self, names: &[String]) -> Result<Vec<String>, TagsError> {
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        for name in names {
            match self.names.get(&key(name)) {
                Some(Some(id)) if seen.insert(id) => ids.push(id.clone()),
                Some(_) => {}
                None => {
                    return Err(invalid(
                        "unknown tag name; recovery must register it before indexing",
                    ));
                }
            }
        }
        Ok(ids)
    }
}

/// Read-side mirror of the registry. Its file identity is checked before reuse;
/// atomic registry replacement invalidates it without reparsing per article.
#[derive(Clone)]
pub(crate) struct CachedResolver {
    dir: std::path::PathBuf,
    state: std::sync::Arc<tokio::sync::Mutex<Option<(FileIdentity, TagResolver)>>>,
}
#[derive(PartialEq, Eq)]
struct FileIdentity {
    modified: Option<std::time::SystemTime>,
    len: u64,
    #[cfg(unix)]
    inode: u64,
}
impl CachedResolver {
    pub(crate) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.into(),
            state: Default::default(),
        }
    }
    #[cfg(test)]
    async fn resolve(&self, names: &[String]) -> Result<Vec<String>, TagsError> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        self.project(false, |resolver| resolver.resolve(names))
            .await
    }
    pub(crate) async fn project_entity_tags(
        &self,
        entry: &mut crate::domain::Entry,
        annotations: &mut [crate::domain::Annotation],
    ) {
        if entry.tags.as_deref().is_none_or(<[String]>::is_empty)
            && annotations
                .iter()
                .all(|annotation| annotation.tags.is_empty())
        {
            if let crate::domain::TagValues::Known(_) = entry.tags {
                entry.tag_ids = crate::domain::TagValues::Known(Vec::new());
            }
            for annotation in annotations {
                annotation.tag_ids = crate::domain::TagValues::Known(Vec::new());
            }
            return;
        }
        if let Err(error) = self
            .project(true, |resolver| {
                if let crate::domain::TagValues::Known(names) = &entry.tags {
                    entry.tag_ids = resolver.registered_ids(names);
                }
                for annotation in annotations {
                    annotation.tag_ids = resolver.registered_ids(&annotation.tags);
                }
                Ok(())
            })
            .await
        {
            log::warn!("could not resolve saved tag IDs: {}", error.code());
        }
    }

    pub(crate) async fn retain_ids(&self, ids: &mut Vec<String>) -> Result<Vec<String>, TagsError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.project(false, |resolver| {
            let deleting = ids
                .iter()
                .filter_map(|id| resolver.deleting_names.get(id).cloned())
                .collect();
            ids.retain(|id| resolver.ids.contains(id));
            Ok(deleting)
        })
        .await
    }
    async fn project<T>(
        &self,
        require_store: bool,
        apply: impl FnOnce(&TagResolver) -> Result<T, TagsError>,
    ) -> Result<T, TagsError> {
        let mut state = self.state.lock().await;
        let identity =
            match crate::fs::symlink_metadata_async(crate::library::tags_path(&self.dir)).await {
                Ok(metadata) => {
                    if !metadata.file_type().is_file() {
                        return Err(invalid("expected a regular tag store"));
                    }
                    #[cfg(unix)]
                    use std::os::unix::fs::MetadataExt;
                    Some(FileIdentity {
                        modified: metadata.modified().ok(),
                        len: metadata.len(),
                        #[cfg(unix)]
                        inode: metadata.ino(),
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            };
        match identity {
            None => {
                *state = None;
                if require_store {
                    return Err(invalid("tag store is missing"));
                }
                apply(&TagResolver::default())
            }
            Some(identity) => {
                if state
                    .as_ref()
                    .is_none_or(|(previous, _)| previous != &identity)
                {
                    *state = Some((identity, Tags::read(&self.dir).await?.resolver()));
                }
                apply(&state.as_ref().unwrap().1)
            }
        }
    }
}

/// Runs entirely inside the Entry lane, so other tag or metadata writes cannot be overwritten.
pub(crate) async fn patch_file(
    dir: &Path,
    id: &str,
    old: &[String],
    new: Option<&str>,
    token: crate::library_writer::WriteToken,
) -> Result<(), crate::library_writer::WriterError> {
    let path = match crate::persistence::entries::find_entry_path(dir, id).await? {
        Some(path) => path,
        None => match crate::library::trash::find_entry_path(dir, id).await? {
            Some(path) => path,
            None => return Ok(()),
        },
    };
    let raw = match crate::fs::read_md_capped(&path).await {
        Ok(raw) => raw,
        Err(crate::fs::ReadMdError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(());
        }
        Err(e) => return Err(crate::persistence::entries::EntryError::from(e).into()),
    };
    crate::md::parse_indexed(&raw, &path).map_err(crate::persistence::entries::EntryError::from)?;
    let fields =
        crate::md::frontmatter_json(&raw).map_err(crate::persistence::entries::EntryError::from)?;
    let old: HashSet<_> = old.iter().map(|name| key(name)).collect();
    let mut updates = Vec::new();
    let names: Vec<String> =
        serde_json::from_value(fields.get("tags").cloned().unwrap_or(serde_json::json!([])))
            .map_err(|e| invalid(&e.to_string()))?;
    let next = rewrite_labels(&names, &old, new);
    if names != next {
        updates.push(("tags", serde_json::json!(next)));
    }
    if let Some(mut annotations) = fields.get("annotations").cloned() {
        let mut changed = false;
        for annotation in annotations
            .as_array_mut()
            .ok_or_else(|| invalid("annotations must be a sequence"))?
        {
            let Some(value) = annotation.get("tags") else {
                continue;
            };
            let labels: Vec<String> =
                serde_json::from_value(value.clone()).map_err(|e| invalid(&e.to_string()))?;
            let next = rewrite_labels(&labels, &old, new);
            if next != labels {
                changed = true;
                let record = annotation
                    .as_object_mut()
                    .ok_or_else(|| invalid("annotation must be a mapping"))?;
                if next.is_empty() {
                    record.remove("tags");
                } else {
                    record.insert("tags".into(), serde_json::json!(next));
                }
            }
        }
        if changed {
            updates.push(("annotations", annotations));
        }
    }
    if !updates.is_empty() {
        crate::persistence::documents::upsert_from_snapshot(
            &path,
            &updates,
            None,
            Some(raw),
            token,
        )
        .await?;
    }
    Ok(())
}

fn rewrite_labels(names: &[String], old: &HashSet<String>, new: Option<&str>) -> Vec<String> {
    let mut replaced = false;
    names
        .iter()
        .filter_map(|name| {
            if !old.contains(&key(name)) {
                return Some(name.clone());
            }
            match new {
                Some(new) if !replaced || old.len() <= 1 => {
                    replaced = true;
                    Some(new.into())
                }
                _ => None,
            }
        })
        .collect()
}

/// Storage operations used by transition dispatchers. No file/index work is
/// performed here: checkpoints follow that work in the producing command.
#[derive(Debug, Clone)]
pub(crate) enum Mutation {
    Rename {
        id: String,
        name: String,
    },
    Merge {
        source: String,
        destination: String,
        source_count: u64,
        destination_count: u64,
    },
    Delete {
        id: String,
    },
    Checkpoint {
        id: String,
        revision: u64,
        phase: Phase,
        progress: Progress,
    },
    Finish {
        id: String,
        revision: u64,
    },
}
#[derive(Debug, Clone, Copy)]
pub(crate) enum Phase {
    Files,
    Index,
}
impl Transition {
    fn revision(&self) -> u64 {
        match self {
            Self::Rename { revision, .. }
            | Self::Merge { revision, .. }
            | Self::Delete { revision, .. } => *revision,
        }
    }
    fn revision_mut(&mut self) -> &mut u64 {
        match self {
            Self::Rename { revision, .. }
            | Self::Merge { revision, .. }
            | Self::Delete { revision, .. } => revision,
        }
    }
    fn files_mut(&mut self) -> &mut Progress {
        match self {
            Self::Rename { files, .. } | Self::Merge { files, .. } | Self::Delete { files, .. } => {
                files
            }
        }
    }
    fn complete(&self) -> bool {
        match self {
            Self::Rename { files, .. } => files.complete,
            Self::Merge { files, index, .. } | Self::Delete { files, index, .. } => {
                files.complete && index.complete
            }
        }
    }
}
impl Tags {
    fn idle(&self, id: &str) -> Result<(), TagsError> {
        self.tag(id)?;
        if self
            .transitions
            .iter()
            .any(|t| t.ids().iter().any(|v| v.as_str() == id))
        {
            return Err(TagsError::Busy);
        }
        Ok(())
    }
    fn transition_mut(&mut self, id: &str, revision: u64) -> Result<&mut Transition, TagsError> {
        self.transitions
            .iter_mut()
            .find(|t| t.ids().iter().any(|v| v.as_str() == id) && t.revision() == revision)
            .ok_or(TagsError::Stale)
    }
    /// Apply the shared article/annotation assignment and alias rules to labels.
    pub(crate) fn set_assignment(
        &self,
        labels: &mut Vec<String>,
        id: &str,
        assigned: bool,
    ) -> Result<String, TagsError> {
        let (canonical, name) = self.assignment(id)?;
        let resolver = self.resolver();
        labels.retain(|label| {
            resolver
                .resolve(std::slice::from_ref(label))
                .map(|ids| !ids.contains(&canonical))
                .unwrap_or(true)
        });
        if assigned {
            labels.push(name);
        }
        Ok(canonical)
    }

    /// Returns the canonical readable name for a new assignment; deletion refuses it.
    pub(crate) fn assignment(&self, id: &str) -> Result<(String, String), TagsError> {
        let tag = self.tag(id)?;
        for transition in &self.transitions {
            match transition {
                Transition::Delete { id: deleting, .. } if deleting == id => {
                    return Err(TagsError::Deleting);
                }
                Transition::Merge {
                    source_id,
                    destination_id,
                    survivor_id,
                    destination_name,
                    ..
                } if id == source_id || id == destination_id => {
                    return Ok((survivor_id.clone(), destination_name.clone()));
                }
                _ => {}
            }
        }
        Ok((tag.id.clone(), tag.name.clone()))
    }
    fn apply(&mut self, mutation: Mutation) -> Result<(), TagsError> {
        match mutation {
            Mutation::Rename { id, name } => {
                self.idle(&id)?;
                valid_name(&name).map_err(|_| TagsError::InvalidName)?;
                if self
                    .resolver()
                    .names
                    .get(&key(&name))
                    .is_some_and(|owner| owner.as_deref() != Some(id.as_str()))
                {
                    return Err(TagsError::Collision);
                }
                let tag = self.tags.iter_mut().find(|t| t.id == id).unwrap();
                let old_name = std::mem::replace(&mut tag.name, name.trim().into());
                self.transitions.push(Transition::Rename {
                    id,
                    old_name,
                    files: Progress::default(),
                    revision: 0,
                });
            }
            Mutation::Merge {
                source,
                destination,
                source_count,
                destination_count,
            } => {
                self.idle(&source)?;
                self.idle(&destination)?;
                if source == destination {
                    return Err(invalid("cannot merge a tag into itself"));
                }
                let survivor_id = if source_count > destination_count {
                    source.clone()
                } else {
                    destination.clone()
                };
                let destination_name = self.tag(&destination)?.name.clone();
                self.transitions.push(Transition::Merge {
                    source_id: source,
                    destination_id: destination,
                    survivor_id,
                    destination_name,
                    files: Progress::default(),
                    index: Progress::default(),
                    revision: 0,
                });
            }
            Mutation::Delete { id } => {
                self.idle(&id)?;
                self.transitions.push(Transition::Delete {
                    id,
                    files: Progress::default(),
                    index: Progress::default(),
                    revision: 0,
                });
            }
            Mutation::Checkpoint {
                id,
                revision,
                phase,
                progress,
            } => {
                progress.validate()?;
                let transition = self.transition_mut(&id, revision)?;
                let current = match phase {
                    Phase::Files => transition.files_mut(),
                    Phase::Index => match transition {
                        Transition::Rename { .. } => {
                            return Err(invalid("rename has no index conversion"));
                        }
                        Transition::Merge { index, .. } | Transition::Delete { index, .. } => index,
                    },
                };
                *current = progress;
                *transition.revision_mut() = revision
                    .checked_add(1)
                    .ok_or_else(|| invalid("transition revision exhausted"))?;
            }
            Mutation::Finish { id, revision } => {
                let transition = self.transition_mut(&id, revision)?.clone();
                if !transition.complete() {
                    return Err(invalid("tag conversion is incomplete"));
                }
                match &transition {
                    Transition::Rename { .. } => {}
                    Transition::Delete { id, .. } => self.tags.retain(|t| &t.id != id),
                    Transition::Merge {
                        source_id,
                        destination_id,
                        survivor_id,
                        destination_name,
                        ..
                    } => {
                        self.tags.retain(|t| {
                            (&t.id != source_id && &t.id != destination_id) || &t.id == survivor_id
                        });
                        self.tags
                            .iter_mut()
                            .find(|t| &t.id == survivor_id)
                            .unwrap()
                            .name = destination_name.clone();
                    }
                }
                self.transitions.retain(|t| t != &transition);
            }
        }
        self.validate()
    }
    pub(crate) async fn mutate_write(
        dir: &Path,
        mutation: Mutation,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, TagsError> {
        let mut store = Self::read(dir).await?;
        store.apply(mutation)?;
        crate::fs::write_atomic_async(
            crate::library::tags_path(dir),
            store.serialize()?.into_bytes(),
            token,
        )
        .await?;
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{library, library_writer::LibraryWriter};

    fn complete() -> Progress {
        Progress {
            complete: true,
            ..Progress::default()
        }
    }
    async fn fixture(names: &[&str]) -> (tempfile::TempDir, LibraryWriter, Tags) {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let store = writer
            .discover_tags(names.iter().map(|s| s.to_string()).collect())
            .await
            .unwrap();
        (dir, writer, store)
    }
    #[tokio::test]
    async fn tag_creation_shares_discovery_identity_and_respects_reserved_names() {
        let (dir, writer, _) = fixture(&[]).await;
        let (created, discovered) = tokio::join!(
            writer.create_tag("Research".into()),
            writer.discover_tags(vec!["RESEARCH".into()])
        );
        let created = created.unwrap();
        let discovered = discovered.unwrap();
        assert_eq!(discovered.tags.len(), 1);
        assert_eq!(created.tag.id, discovered.tags[0].id);
        let id = created.tag.id;
        writer
            .mutate_tags(Mutation::Rename {
                id: id.clone(),
                name: "After".into(),
            })
            .await
            .unwrap();
        let before = tokio::fs::read(library::tags_path(dir.path()))
            .await
            .unwrap();
        let alias = writer.create_tag("Research".into()).await.unwrap();
        assert!(!alias.created);
        assert_eq!(
            alias.tag,
            Tag {
                id: id.clone(),
                name: "After".into()
            }
        );
        assert_eq!(
            tokio::fs::read(library::tags_path(dir.path()))
                .await
                .unwrap(),
            before
        );
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 0,
                phase: Phase::Files,
                progress: complete(),
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Finish {
                id: id.clone(),
                revision: 1,
            })
            .await
            .unwrap();
        writer.mutate_tags(Mutation::Delete { id }).await.unwrap();
        assert!(matches!(
            writer.create_tag("After".into()).await,
            Err(crate::library_writer::WriterError::Tags(
                TagsError::Deleting
            ))
        ));
        assert_eq!(Tags::read(dir.path()).await.unwrap().tags.len(), 1);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_creation_comparison_concurrency_and_restart() {
        let (dir, writer, _) = fixture(&[
            "Research", "straße", "strasse", "---", "École", "école", "é", "e\u{301}",
        ])
        .await;
        let mut tasks = Vec::new();
        for _ in 0..12 {
            let writer = writer.clone();
            tasks.push(tokio::spawn(async move {
                writer
                    .discover_tags(vec![" RESEARCH ".into()])
                    .await
                    .unwrap()
            }));
        }
        for task in tasks {
            assert_eq!(task.await.unwrap().tags.len(), 7);
        }
        let store = Tags::read(dir.path()).await.unwrap();
        assert_eq!(store.tags[0].name, "Research");
        assert_eq!(
            store
                .resolver()
                .resolve(&["Research".into(), "research".into()])
                .unwrap(),
            vec![store.tags[0].id.clone()]
        );
        assert_ne!(
            store.resolver().resolve(&["straße".into()]).unwrap(),
            store.resolver().resolve(&["strasse".into()]).unwrap()
        );
        assert!(writer.discover_tags(vec!["  ".into()]).await.is_err());
        assert_eq!(Tags::read(dir.path()).await.unwrap(), store);
        writer.shutdown().await;
        assert_eq!(Tags::read(dir.path()).await.unwrap(), store);
        let isolated = tempfile::tempdir().unwrap();
        assert!(Tags::read(isolated.path()).await.unwrap().tags.is_empty());
        assert!(!library::tags_path(isolated.path()).exists());
    }
    #[tokio::test]
    async fn tag_rename_checkpoint_reservation_and_retirement() {
        let (dir, writer, store) = fixture(&["Before", "Other"]).await;
        let id = store.tags[0].id.clone();
        let renamed = writer
            .mutate_tags(Mutation::Rename {
                id: id.clone(),
                name: "After".into(),
            })
            .await
            .unwrap();
        let resolver = Tags::read(dir.path()).await.unwrap().resolver();
        assert_eq!(
            resolver
                .resolve(&["Before".into(), "After".into()])
                .unwrap(),
            vec![id.clone()]
        );
        assert!(
            writer
                .mutate_tags(Mutation::Delete { id: id.clone() })
                .await
                .is_err()
        );
        assert!(
            writer
                .mutate_tags(Mutation::Rename {
                    id: store.tags[1].id.clone(),
                    name: "Before".into()
                })
                .await
                .is_err()
        );
        assert!(
            writer
                .mutate_tags(Mutation::Finish {
                    id: id.clone(),
                    revision: 0
                })
                .await
                .is_err()
        );
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 0,
                phase: Phase::Files,
                progress: complete(),
            })
            .await
            .unwrap();
        // Newly encountered old labels invalidate completed scans and stale checkpoints.
        let observed = writer.discover_tags(vec!["Before".into()]).await.unwrap();
        assert_eq!(observed.tags.len(), renamed.tags.len());
        assert!(
            writer
                .mutate_tags(Mutation::Finish {
                    id: id.clone(),
                    revision: 1
                })
                .await
                .is_err()
        );
        assert!(
            writer
                .mutate_tags(Mutation::Finish {
                    id: id.clone(),
                    revision: 2
                })
                .await
                .is_err()
        );
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 2,
                phase: Phase::Files,
                progress: complete(),
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Finish {
                id: id.clone(),
                revision: 3,
            })
            .await
            .unwrap();
        let final_store = writer.discover_tags(vec!["Before".into()]).await.unwrap();
        assert_ne!(
            final_store.resolver().resolve(&["Before".into()]).unwrap(),
            vec![id]
        );
        writer.shutdown().await;
    }
    #[tokio::test]
    async fn tag_merge_persists_survivor_and_requires_both_phases() {
        for (source_count, destination_count, survivor_index) in [(7, 2, 0), (2, 7, 1), (2, 2, 1)] {
            let (dir, writer, store) = fixture(&["Source", "Destination"]).await;
            let source = store.tags[0].id.clone();
            let destination = store.tags[1].id.clone();
            writer
                .mutate_tags(Mutation::Merge {
                    source: source.clone(),
                    destination: destination.clone(),
                    source_count,
                    destination_count,
                })
                .await
                .unwrap();
            let restarted = Tags::read(dir.path()).await.unwrap();
            let survivor = store.tags[survivor_index].id.clone();
            assert_eq!(
                restarted
                    .resolver()
                    .resolve(&["Source".into(), "Destination".into()])
                    .unwrap(),
                vec![survivor.clone()]
            );
            assert_eq!(
                restarted.assignment(&source).unwrap(),
                (survivor.clone(), "Destination".into())
            );
            assert!(
                writer
                    .mutate_tags(Mutation::Delete { id: destination })
                    .await
                    .is_err()
            );
            writer
                .mutate_tags(Mutation::Checkpoint {
                    id: source.clone(),
                    revision: 0,
                    phase: Phase::Files,
                    progress: complete(),
                })
                .await
                .unwrap();
            assert!(
                writer
                    .mutate_tags(Mutation::Finish {
                        id: source.clone(),
                        revision: 1
                    })
                    .await
                    .is_err()
            );
            writer
                .mutate_tags(Mutation::Checkpoint {
                    id: source.clone(),
                    revision: 1,
                    phase: Phase::Index,
                    progress: complete(),
                })
                .await
                .unwrap();
            let done = writer
                .mutate_tags(Mutation::Finish {
                    id: source,
                    revision: 2,
                })
                .await
                .unwrap();
            assert_eq!(
                done.tags,
                vec![Tag {
                    id: survivor,
                    name: "Destination".into()
                }]
            );
            writer.shutdown().await;
        }
    }
    #[tokio::test]
    async fn tag_delete_reserves_name_until_cleanup_and_preserves_unrelated_state() {
        let (dir, writer, store) = fixture(&["Deleting", "Keep"]).await;
        let id = store.tags[0].id.clone();
        writer
            .mutate_tags(Mutation::Delete { id: id.clone() })
            .await
            .unwrap();
        let deleting = Tags::read(dir.path()).await.unwrap();
        assert!(deleting.assignment(&id).is_err());
        assert!(
            deleting
                .resolver()
                .resolve(&["Deleting".into()])
                .unwrap()
                .is_empty()
        );
        let observed = writer
            .discover_tags(vec!["Deleting".into(), "New".into()])
            .await
            .unwrap();
        assert_eq!(observed.tags.len(), 3);
        assert_eq!(observed.tags[1], store.tags[1]);
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 1,
                phase: Phase::Files,
                progress: complete(),
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 2,
                phase: Phase::Index,
                progress: complete(),
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Finish {
                id: id.clone(),
                revision: 3,
            })
            .await
            .unwrap();
        let recreated = writer.discover_tags(vec!["Deleting".into()]).await.unwrap();
        assert_ne!(
            recreated.resolver().resolve(&["Deleting".into()]).unwrap(),
            vec![id]
        );
        writer.shutdown().await;
    }
    #[tokio::test]
    async fn tag_malformed_store_and_stale_checkpoint_are_not_overwritten() {
        let (dir, writer, store) = fixture(&["Before"]).await;
        let id = store.tags[0].id.clone();
        writer
            .mutate_tags(Mutation::Rename {
                id: id.clone(),
                name: "After".into(),
            })
            .await
            .unwrap();
        let pending = Progress {
            pending: vec!["entry-1".into()],
            ..Progress::default()
        };
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 0,
                phase: Phase::Files,
                progress: pending,
            })
            .await
            .unwrap();
        let before = tokio::fs::read(library::tags_path(dir.path()))
            .await
            .unwrap();
        assert!(
            writer
                .mutate_tags(Mutation::Checkpoint {
                    id,
                    revision: 0,
                    phase: Phase::Files,
                    progress: complete()
                })
                .await
                .is_err()
        );
        assert_eq!(
            tokio::fs::read(library::tags_path(dir.path()))
                .await
                .unwrap(),
            before
        );
        for malformed in [
            "tags: [broken",
            "tags: []\nunknown: true\n",
            "tags: &t []\n",
            "tags: [{id: bad, name: test}]\n",
        ] {
            tokio::fs::write(library::tags_path(dir.path()), malformed)
                .await
                .unwrap();
            assert!(writer.discover_tags(vec!["New".into()]).await.is_err());
            assert_eq!(
                tokio::fs::read_to_string(library::tags_path(dir.path()))
                    .await
                    .unwrap(),
                malformed
            );
        }
        writer.shutdown().await;
    }
    #[tokio::test]
    async fn tag_late_discovery_invalidates_file_and_index_completion() {
        let (_dir, writer, store) = fixture(&["Old", "Destination"]).await;
        let id = store.tags[0].id.clone();
        writer
            .mutate_tags(Mutation::Merge {
                source: id.clone(),
                destination: store.tags[1].id.clone(),
                source_count: 2,
                destination_count: 1,
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 0,
                phase: Phase::Files,
                progress: complete(),
            })
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision: 1,
                phase: Phase::Index,
                progress: complete(),
            })
            .await
            .unwrap();
        let observed = writer.discover_tags(vec!["Old".into()]).await.unwrap();
        assert!(
            matches!(&observed.transitions[0], Transition::Merge {files, index, revision: 3, ..} if !files.complete && !index.complete)
        );
        assert!(
            writer
                .mutate_tags(Mutation::Finish { id, revision: 3 })
                .await
                .is_err()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_registry_round_trips_more_than_strict_default_sequence_limit() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let names = (0..1025).map(|i| format!("tag-{i}")).collect();
        let stored = writer.discover_tags(names).await.unwrap();
        assert_eq!(Tags::read(dir.path()).await.unwrap(), stored);
        writer.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "measures registry parsing and lookup independently of article corpus size"]
    async fn tag_registry_snapshot_costs() {
        use std::time::Instant;
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let mut store = Tags::default();
        let names: Vec<String> = (0..10_000).map(|i| format!("tag-{i}")).collect();
        let started = Instant::now();
        store.discover(&names).unwrap();
        store.write_upgrade(dir.path(), &lock).await.unwrap();
        println!(
            "tag_registry definitions=10000 write_ms={} bytes={}",
            started.elapsed().as_millis(),
            store.serialize().unwrap().len()
        );
        let started = Instant::now();
        let loaded = Tags::read(dir.path()).await.unwrap();
        let resolver = loaded.resolver();
        println!(
            "tag_registry read_and_resolver_ms={}",
            started.elapsed().as_millis()
        );
        let started = Instant::now();
        for i in 0..2_000_000 {
            let resolved = resolver.resolve(&[names[i % names.len()].clone()]).unwrap();
            assert_eq!(resolved, vec![store.tags[i % store.tags.len()].id.clone()]);
        }
        println!(
            "tag_registry lookups=2000000 resolve_ms={}",
            started.elapsed().as_millis()
        );
    }

    #[tokio::test]
    async fn a_name_is_compared_and_shown_as_text() {
        let (dir, writer, store) = fixture(&["R&amp;D", "Using &lt;canvas&gt;"]).await;
        let resolver = store.resolver();
        for (written, at) in [
            ("R&amp;D", 0),
            // Names written in another editor.
            ("R&D", 0),
            (" r&d ", 0),
            ("Using <canvas>", 1),
        ] {
            let ids = resolver.resolve(&[written.into()]).unwrap();
            assert_eq!(ids, [store.tags[at].id.clone()], "{written}");
        }
        let again = writer.create_tag("R&D".into()).await.unwrap();
        assert!(!again.created);
        assert_eq!(again.tag.name_text(), "R&D");
        // A new name keeps its `<` when it is saved and shown.
        let new = writer.create_tag("The <b> tag".into()).await.unwrap();
        assert_eq!(new.tag.name_text(), "The <b> tag");
        writer.shutdown().await;
        drop(dir);
    }

    #[tokio::test]
    async fn tag_cached_resolution_follows_atomic_registry_replacements() {
        let (dir, writer, store) = fixture(&["Before"]).await;
        let cached = CachedResolver::new(dir.path());
        assert_eq!(
            cached.resolve(&["Before".into()]).await.unwrap(),
            vec![store.tags[0].id.clone()]
        );
        writer
            .mutate_tags(Mutation::Rename {
                id: store.tags[0].id.clone(),
                name: "After".into(),
            })
            .await
            .unwrap();
        assert_eq!(
            cached.resolve(&["After".into()]).await.unwrap(),
            vec![store.tags[0].id.clone()]
        );
        writer.shutdown().await;
    }
}
