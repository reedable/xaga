//! The library's ordered favorite membership. Entity files and query rows do not own favorites.
use noyalib::{ParserConfig, policy::DenyAnchors};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum FavoriteTarget {
    Entry {
        id: String,
    },
    Feed {
        id: String,
    },
    Topic {
        id: String,
    },
    Site {
        hostname: String,
    },
    #[serde(rename = "smart-folder")]
    SmartFolder {
        id: String,
    },
    Tag {
        id: String,
    },
    History {
        id: String,
    },
}

impl FavoriteTarget {
    /// Canonical identity at every persistence/command boundary.
    pub fn normalized(mut self) -> Result<Self, FavoritesError> {
        self.validate()?;
        if let Self::Site { hostname } = &mut self {
            *hostname = crate::site::normalize_favorite_hostname(hostname)
                .ok_or(FavoritesError::InvalidTarget)?;
        }
        Ok(self)
    }

    pub(crate) fn validate(&self) -> Result<(), FavoritesError> {
        match self {
            Self::Site { hostname } => crate::site::normalize_favorite_hostname(hostname)
                .map(|_| ())
                .ok_or(FavoritesError::InvalidTarget),
            Self::History { id } => {
                if matches!(
                    id.as_str(),
                    "today" | "lastSevenDays" | "lastThirtyDays" | "yearToDate"
                ) || id
                    .parse::<i32>()
                    .is_ok_and(|year| (1..=9999).contains(&year) && year.to_string() == *id)
                {
                    Ok(())
                } else {
                    Err(FavoritesError::InvalidTarget)
                }
            }
            Self::Entry { id }
            | Self::Feed { id }
            | Self::Topic { id }
            | Self::SmartFolder { id }
            | Self::Tag { id } => {
                if crate::persistence::entries::is_safe_id(id) {
                    Ok(())
                } else {
                    Err(FavoritesError::InvalidTarget)
                }
            }
        }
    }
}

/// Ordered navigation nodes; target identity is independent of group placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum FavoriteNode {
    Group {
        id: String,
        title: String,
        children: Vec<FavoriteNode>,
    },
    #[serde(untagged)]
    Target(FavoriteTarget),
}

impl From<FavoriteTarget> for FavoriteNode {
    fn from(target: FavoriteTarget) -> Self {
        Self::Target(target)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum FavoriteEdit {
    CreateGroup {
        id: String,
        title: String,
        parent: Option<String>,
    },
    RenameGroup {
        id: String,
        title: String,
    },
    DeleteGroup {
        id: String,
    },
    Move {
        node: FavoriteNodeRef,
        parent: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FavoritePlacement {
    pub parent: Option<String>,
    pub move_existing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum FavoriteNodeRef {
    Group {
        id: String,
    },
    #[serde(untagged)]
    Target(FavoriteTarget),
}

fn matches_node(node: &FavoriteNode, reference: &FavoriteNodeRef) -> bool {
    match (node, reference) {
        (FavoriteNode::Group { id, .. }, FavoriteNodeRef::Group { id: other }) => id == other,
        (FavoriteNode::Target(target), FavoriteNodeRef::Target(other)) => target == other,
        _ => false,
    }
}

fn container<'a>(
    nodes: &'a mut Vec<FavoriteNode>,
    parent: Option<&str>,
) -> Option<&'a mut Vec<FavoriteNode>> {
    let Some(parent) = parent else {
        return Some(nodes);
    };
    for node in nodes {
        if let FavoriteNode::Group { id, children, .. } = node {
            if id == parent {
                return Some(children);
            }
            if let Some(found) = container(children, Some(parent)) {
                return Some(found);
            }
        }
    }
    None
}

fn take_node(
    nodes: &mut Vec<FavoriteNode>,
    reference: &FavoriteNodeRef,
    promote: bool,
) -> Option<FavoriteNode> {
    if let Some(index) = nodes.iter().position(|node| matches_node(node, reference)) {
        let node = nodes.remove(index);
        if promote {
            if let FavoriteNode::Group { children, .. } = &node {
                nodes.splice(index..index, children.iter().cloned());
            }
        }
        return Some(node);
    }
    for node in nodes {
        if let FavoriteNode::Group { children, .. } = node {
            if let Some(found) = take_node(children, reference, promote) {
                return Some(found);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Favorites {
    pub favorites: Vec<FavoriteNode>,
}

/// The top-level key of the store until 0.33.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyFavorites {
    pins: Vec<FavoriteNode>,
}

const MAX_STORE_BYTES: usize = 12 * 1024 * 1024;

async fn read_store(path: &Path) -> Result<Option<String>, FavoritesError> {
    use tokio::io::AsyncReadExt;
    let file = match crate::fs::open_async(path).await {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STORE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() > MAX_STORE_BYTES {
        return Err(FavoritesError::Format("store exceeds 12 MiB".into()));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|e| FavoritesError::Format(e.to_string()))
}

fn parse<T: serde::de::DeserializeOwned + 'static>(raw: &str) -> Result<T, FavoritesError> {
    noyalib::from_str_with_config(raw, &ParserConfig::strict().with_policy(DenyAnchors))
        .map_err(|e| FavoritesError::Format(e.to_string()))
}

#[derive(Debug, thiserror::Error)]
pub enum FavoritesError {
    #[error("favorite store IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid favorite store: {0}")]
    Format(String),
    #[error("invalid favorite target")]
    InvalidTarget,
    #[error("favorite destination unavailable")]
    DestinationUnavailable,
    #[error("duplicate favorite group path")]
    DuplicateGroupPath(Vec<String>),
}
impl FavoritesError {
    crate::error_codes! {
        pub,
        Self::DuplicateGroupPath(_) => "favorites:duplicate-group-path",
        Self::DestinationUnavailable => "favorites:destination-unavailable",
        _ => "favorites:invalid-store",
    }
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            Self::DestinationUnavailable => {
                "This favorite folder is no longer available. Choose another location."
            }
            _ => "Couldn't read or save Favorites.",
        }
    }
}

fn group_paths(nodes: &[FavoriteNode]) -> HashMap<&str, Vec<&str>> {
    fn visit<'a>(
        nodes: &'a [FavoriteNode],
        path: &mut Vec<&'a str>,
        paths: &mut HashMap<&'a str, Vec<&'a str>>,
    ) {
        for node in nodes {
            if let FavoriteNode::Group {
                id,
                title,
                children,
            } = node
            {
                path.push(title.trim());
                paths.insert(id, path.clone());
                visit(children, path, paths);
                path.pop();
            }
        }
    }
    let mut paths = HashMap::new();
    visit(nodes, &mut Vec::new(), &mut paths);
    paths
}

impl Favorites {
    fn validate(&self) -> Result<(), FavoritesError> {
        fn visit(
            nodes: &[FavoriteNode],
            depth: usize,
            targets: &mut HashSet<FavoriteTarget>,
            groups: &mut HashSet<String>,
        ) -> Result<(), FavoritesError> {
            // Strict YAML already bounds structural depth to 64. Bound typed IPC
            // and constructed trees as well, before recursive encoding/traversal.
            if depth > 24 {
                return Err(FavoritesError::Format("groups exceed 24 levels".into()));
            }
            for node in nodes {
                match node {
                    FavoriteNode::Target(target) => {
                        target.validate()?;
                        if !targets.insert(target.clone()) {
                            return Err(FavoritesError::Format("duplicate target".into()));
                        }
                    }
                    FavoriteNode::Group {
                        id,
                        title,
                        children,
                    } => {
                        if !crate::persistence::entries::is_safe_id(id)
                            || title.trim().is_empty()
                            || !groups.insert(id.clone())
                        {
                            return Err(FavoritesError::Format(
                                "invalid or duplicate group".into(),
                            ));
                        }
                        visit(children, depth + 1, targets, groups)?;
                    }
                }
            }
            Ok(())
        }
        visit(&self.favorites, 0, &mut HashSet::new(), &mut HashSet::new())
    }

    fn normalize(&mut self) -> Result<(), FavoritesError> {
        fn visit(nodes: &mut [FavoriteNode]) -> Result<(), FavoritesError> {
            for node in nodes {
                match node {
                    FavoriteNode::Target(target) => *target = target.clone().normalized()?,
                    FavoriteNode::Group {
                        title, children, ..
                    } => {
                        *title = title.trim().into();
                        visit(children)?;
                    }
                }
            }
            Ok(())
        }
        self.validate()?;
        visit(&mut self.favorites)?;
        self.validate()
    }

    /// Flatten only target references for membership, recovery and cache projection.
    pub(crate) fn targets(&self) -> Vec<FavoriteTarget> {
        fn visit(nodes: &[FavoriteNode], result: &mut Vec<FavoriteTarget>) {
            for node in nodes {
                match node {
                    FavoriteNode::Target(target) => result.push(target.clone()),
                    FavoriteNode::Group { children, .. } => visit(children, result),
                }
            }
        }
        let mut targets = Vec::new();
        visit(&self.favorites, &mut targets);
        targets
    }

    fn edit(&mut self, edit: FavoriteEdit) -> Result<(), FavoritesError> {
        let invalid = || FavoritesError::Format("group or destination unavailable".into());
        match edit {
            FavoriteEdit::CreateGroup { id, title, parent } => {
                container(&mut self.favorites, parent.as_deref())
                    .ok_or_else(invalid)?
                    .push(FavoriteNode::Group {
                        id,
                        title,
                        children: vec![],
                    });
            }
            FavoriteEdit::RenameGroup { id, title } => {
                fn rename(nodes: &mut [FavoriteNode], id: &str, title: &str) -> bool {
                    for node in nodes {
                        if let FavoriteNode::Group {
                            id: current,
                            title: current_title,
                            children,
                        } = node
                        {
                            if current == id {
                                *current_title = title.into();
                                return true;
                            }
                            if rename(children, id, title) {
                                return true;
                            }
                        }
                    }
                    false
                }
                if !rename(&mut self.favorites, &id, &title) {
                    return Err(invalid());
                }
            }
            FavoriteEdit::DeleteGroup { id } => {
                take_node(&mut self.favorites, &FavoriteNodeRef::Group { id }, true)
                    .ok_or_else(invalid)?;
            }
            FavoriteEdit::Move { node, parent } => {
                let node = match node {
                    FavoriteNodeRef::Target(target) => {
                        FavoriteNodeRef::Target(target.normalized()?)
                    }
                    group => group,
                };
                // Removing first excludes both the group itself and its descendants
                // from valid destinations. An error never reaches the file write.
                let moved = take_node(&mut self.favorites, &node, false).ok_or_else(invalid)?;
                container(&mut self.favorites, parent.as_deref())
                    .ok_or_else(invalid)?
                    .push(moved);
            }
        }
        self.normalize()
    }

    pub(crate) async fn organize(
        dir: &Path,
        edit: FavoriteEdit,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, FavoritesError> {
        let mut store = Self::read(dir).await?;
        if matches!(
            &edit,
            FavoriteEdit::Move {
                node: FavoriteNodeRef::Target(_),
                ..
            }
        ) {
            store.edit(edit)?;
        } else {
            let mut updated = store.clone();
            let edited_group = match &edit {
                FavoriteEdit::CreateGroup { id, .. }
                | FavoriteEdit::RenameGroup { id, .. }
                | FavoriteEdit::Move {
                    node: FavoriteNodeRef::Group { id },
                    ..
                } => Some(id.clone()),
                _ => None,
            };
            updated.edit(edit)?;
            let previous = group_paths(&store.favorites);
            let current = group_paths(&updated.favorites);
            let mut first_at_path = HashMap::new();
            for (id, path) in &current {
                if let Some(first_id) = first_at_path.insert(path, *id) {
                    // A collision is grandfathered only if the same groups already
                    // shared a path before the edit and neither is the edited group.
                    if previous.get(*id) != previous.get(first_id)
                        || edited_group.as_deref() == Some(*id)
                        || edited_group.as_deref() == Some(first_id)
                    {
                        return Err(FavoritesError::DuplicateGroupPath(
                            path.iter()
                                .map(|title| crate::html_text::html_to_text(title))
                                .collect(),
                        ));
                    }
                }
            }
            store = updated;
        }
        let yaml = store.serialize()?;
        crate::fs::write_atomic_async(
            crate::library::favorites_path(dir),
            yaml.into_bytes(),
            token,
        )
        .await?;
        Ok(store)
    }

    /// The store that the 0.37 upgrade writes, or `None` when no title needs escaping.
    pub(crate) fn with_escaped_titles(mut self) -> Result<Option<String>, FavoritesError> {
        fn escape(nodes: &mut [FavoriteNode]) {
            for node in nodes {
                if let FavoriteNode::Group {
                    title, children, ..
                } = node
                {
                    *title = crate::html_text::escape_text(title);
                    escape(children);
                }
            }
        }
        let before = self.clone();
        escape(&mut self.favorites);
        (self != before).then(|| self.serialize()).transpose()
    }

    /// Validated encoding shared with the explicit offline converter.
    pub(crate) fn serialize(&self) -> Result<String, FavoritesError> {
        let mut normalized = self.clone();
        normalized.normalize()?;
        let yaml = noyalib::to_string_with_config(
            &normalized,
            &noyalib::SerializerConfig::new().block_scalars(false),
        )
        .map_err(|error| FavoritesError::Format(error.to_string()))?;
        if yaml.len() > MAX_STORE_BYTES {
            return Err(FavoritesError::Format("store exceeds 12 MiB".into()));
        }
        Ok(yaml)
    }
    /// Missing stores are empty. Malformed stores fail closed before any mutation.
    /// A library without `favorites.yaml` may still have the `pins.yaml` it replaced:
    /// read-only opening does not upgrade.
    pub async fn read(dir: &Path) -> Result<Self, FavoritesError> {
        if let Some(raw) = read_store(&crate::library::favorites_path(dir)).await? {
            return parse::<Self>(&raw)?.normalized();
        }
        let Some(raw) = read_store(&crate::library::legacy_favorites_path(dir)).await? else {
            return Ok(Self::default());
        };
        let LegacyFavorites { pins: favorites } = parse(&raw)?;
        Self { favorites }.normalized()
    }

    fn normalized(mut self) -> Result<Self, FavoritesError> {
        self.normalize()?;
        Ok(self)
    }

    /// Read the visible favorite tree, excluding Articles whose saved files are in Trash.
    pub async fn read_visible(dir: &Path) -> Result<Self, FavoritesError> {
        let mut store = Self::read(dir).await?;
        let mut hidden = std::collections::HashSet::new();
        for target in store.targets() {
            if let FavoriteTarget::Entry { id } = target
                && crate::library::trash::find_entry_path(dir, &id)
                    .await
                    .map_err(std::io::Error::other)?
                    .is_some()
            {
                hidden.insert(id);
            }
        }
        remove_entry_targets(&mut store.favorites, &hidden);
        Ok(store)
    }

    /// Resolve article targets from source files using this one membership snapshot.
    /// Missing targets remain in the store and are represented by the UI resolver.
    pub async fn list_entries(
        &self,
        dir: &Path,
    ) -> Result<Vec<crate::types::Entry>, crate::persistence::entries::EntryError> {
        use crate::persistence::entries::{EntryError, read_entry_metadata};
        let mut entries = Vec::new();
        for target in &self.targets() {
            if let FavoriteTarget::Entry { id } = target {
                match read_entry_metadata(dir, id).await {
                    Ok(mut entry) => {
                        entry.is_favorite = true;
                        entries.push(entry);
                    }
                    Err(EntryError::NotFound) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(entries)
    }

    pub(crate) fn contains(&self, target: &FavoriteTarget) -> bool {
        self.targets().contains(target)
    }

    /// Replace favorites on the two merged tags with one favorite on the survivor. Where both
    /// were favorited, the destination's favorite keeps its place and the other is removed.
    /// Repeating the replacement changes nothing, so recovery can resume it.
    fn merge_tags(&mut self, source: &str, destination: &str, survivor: &str) {
        fn visit(
            nodes: &mut Vec<FavoriteNode>,
            merged: [&FavoriteTarget; 2],
            keep: &FavoriteTarget,
            survivor: &FavoriteTarget,
        ) {
            nodes.retain_mut(|node| match node {
                FavoriteNode::Target(target) if merged.contains(&&*target) => {
                    let kept = target == keep;
                    if kept {
                        *target = survivor.clone();
                    }
                    kept
                }
                FavoriteNode::Group { children, .. } => {
                    visit(children, merged, keep, survivor);
                    true
                }
                _ => true,
            });
        }
        let tag = |id: &str| FavoriteTarget::Tag { id: id.into() };
        let (source, destination, survivor) = (tag(source), tag(destination), tag(survivor));
        let keep = if self.contains(&destination) {
            &destination
        } else {
            &source
        };
        visit(
            &mut self.favorites,
            [&source, &destination],
            keep,
            &survivor,
        );
    }

    /// The final step of a tag merge, run before the transition is retired.
    pub(crate) async fn merge_tag_favorites(
        dir: &Path,
        source: &str,
        destination: &str,
        survivor: &str,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, FavoritesError> {
        let mut store = Self::read(dir).await?;
        let before = store.clone();
        store.merge_tags(source, destination, survivor);
        if store != before {
            let yaml = store.serialize()?;
            crate::fs::write_atomic_async(
                crate::library::favorites_path(dir),
                yaml.into_bytes(),
                token,
            )
            .await?;
        }
        Ok(store)
    }

    pub(crate) async fn remove_deleted_entries(
        dir: &Path,
        ids: &std::collections::HashSet<String>,
        token: crate::library_writer::WriteToken,
    ) -> Result<(), FavoritesError> {
        let mut store = Self::read(dir).await?;
        if store
            .targets()
            .iter()
            .any(|target| matches!(target, FavoriteTarget::Entry { id } if ids.contains(id)))
        {
            remove_entry_targets(&mut store.favorites, ids);
            let yaml = store.serialize()?;
            crate::fs::write_atomic_async(
                crate::library::favorites_path(dir),
                yaml.into_bytes(),
                token,
            )
            .await?;
        }
        Ok(())
    }

    pub(crate) async fn set(
        dir: &Path,
        target: FavoriteTarget,
        favorited: bool,
        placement: Option<FavoritePlacement>,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, FavoritesError> {
        let target = target.normalized()?;
        if let FavoriteTarget::Entry { id } = &target {
            crate::persistence::entries::require_active_destination(dir, id)
                .await
                .map_err(std::io::Error::other)?;
        }
        let mut store = Self::read(dir).await?;
        let reference = FavoriteNodeRef::Target(target.clone());
        if favorited {
            let parent = placement
                .as_ref()
                .and_then(|placement| placement.parent.as_deref());
            if !placement
                .as_ref()
                .is_some_and(|placement| placement.move_existing)
                && store.contains(&target)
            {
                return Ok(store);
            }
            let unavailable = || FavoritesError::DestinationUnavailable;
            let destination = container(&mut store.favorites, parent).ok_or_else(unavailable)?;
            if destination
                .iter()
                .any(|node| matches_node(node, &reference))
            {
                return Ok(store);
            }
            take_node(&mut store.favorites, &reference, false);
            container(&mut store.favorites, parent)
                .ok_or_else(unavailable)?
                .push(target.into());
        } else if take_node(&mut store.favorites, &reference, false).is_none() {
            return Ok(store);
        }
        let yaml = store.serialize()?;
        crate::fs::write_atomic_async(
            crate::library::favorites_path(dir),
            yaml.into_bytes(),
            token,
        )
        .await?;
        Ok(store)
    }
}

fn remove_entry_targets(nodes: &mut Vec<FavoriteNode>, ids: &std::collections::HashSet<String>) {
    nodes.retain_mut(|node| match node {
        FavoriteNode::Target(FavoriteTarget::Entry { id }) => !ids.contains(id),
        FavoriteNode::Group { children, .. } => {
            remove_entry_targets(children, ids);
            true
        }
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{library, library_writer::LibraryWriter};

    fn group(id: &str, title: &str, children: Vec<FavoriteNode>) -> FavoriteNode {
        FavoriteNode::Group {
            id: id.into(),
            title: title.into(),
            children,
        }
    }

    fn create_group(id: &str, title: &str, parent: Option<&str>) -> FavoriteEdit {
        FavoriteEdit::CreateGroup {
            id: id.into(),
            title: title.into(),
            parent: parent.map(str::to_owned),
        }
    }

    fn rename_group(id: &str, title: &str) -> FavoriteEdit {
        FavoriteEdit::RenameGroup {
            id: id.into(),
            title: title.into(),
        }
    }

    fn move_group(id: &str, parent: Option<&str>) -> FavoriteEdit {
        FavoriteEdit::Move {
            node: FavoriteNodeRef::Group { id: id.into() },
            parent: parent.map(str::to_owned),
        }
    }

    #[tokio::test]
    async fn group_path_conflicts_are_checked_without_rewriting_legacy_duplicates() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let path = library::favorites_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let legacy = Favorites {
            favorites: vec![
                group(
                    "work",
                    "Work",
                    vec![
                        group("first", "Research", vec![]),
                        group("second", "Research", vec![]),
                        group(
                            "drafts",
                            "Drafts",
                            vec![group("promoted", "Research", vec![])],
                        ),
                    ],
                ),
                group(
                    "personal",
                    "Personal",
                    vec![group("other", "Research", vec![])],
                ),
            ],
        };
        std::fs::write(&path, legacy.serialize().unwrap()).unwrap();
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), legacy);
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
        let before = std::fs::read(&path).unwrap();

        for (edit, expected) in [
            (create_group("new", " Work ", None), vec!["Work"]),
            (
                create_group("new", " Research ", Some("work")),
                vec!["Work", "Research"],
            ),
            (rename_group("first", "Research"), vec!["Work", "Research"]),
            (move_group("first", Some("work")), vec!["Work", "Research"]),
            (move_group("other", Some("work")), vec!["Work", "Research"]),
            (
                FavoriteEdit::DeleteGroup {
                    id: "drafts".into(),
                },
                vec!["Work", "Research"],
            ),
        ] {
            let error = writer.organize_favorites(edit).await.unwrap_err();
            assert!(
                matches!(error, WriterError::Favorites(FavoritesError::DuplicateGroupPath(path)) if path == expected)
            );
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        writer
            .organize_favorites(create_group("slash", "Work / Research", None))
            .await
            .unwrap();
        writer
            .organize_favorites(rename_group("work", "Projects"))
            .await
            .unwrap();
        writer
            .organize_favorites(move_group("work", Some("personal")))
            .await
            .unwrap();
        writer
            .organize_favorites(rename_group("first", "Notes"))
            .await
            .unwrap();
        writer
            .organize_favorites(move_group("second", Some("work")))
            .await
            .unwrap();
        assert!(matches!(
            writer.organize_favorites(FavoriteEdit::DeleteGroup { id: "work".into() }).await,
            Err(WriterError::Favorites(FavoritesError::DuplicateGroupPath(path))) if path == ["Personal", "Research"]
        ));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn concurrent_group_creates_cannot_save_the_same_path() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let (first, second) = tokio::join!(
            writer.organize_favorites(create_group("first", "Research", None)),
            writer.organize_favorites(create_group("second", "Research", None))
        );
        let (saved, rejected) = match (first, second) {
            (Ok(saved), Err(rejected)) | (Err(rejected), Ok(saved)) => (saved, rejected),
            outcomes => panic!("expected one successful write, got {outcomes:?}"),
        };
        assert!(
            matches!(rejected, WriterError::Favorites(FavoritesError::DuplicateGroupPath(path)) if path == ["Research"])
        );
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), saved);
        assert_eq!(saved.favorites.len(), 1);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn placement_appends_once_and_preserves_same_folder_order() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        writer
            .organize_favorites(create_group("work", "Work", None))
            .await
            .unwrap();
        writer
            .organize_favorites(create_group("drafts", "Drafts", Some("work")))
            .await
            .unwrap();

        let first = FavoriteTarget::Entry { id: "first".into() };
        let second = FavoriteTarget::Entry {
            id: "second".into(),
        };
        let placement = |parent: Option<&str>, move_existing| {
            Some(FavoritePlacement {
                parent: parent.map(str::to_owned),
                move_existing,
            })
        };
        writer
            .set_favorite_with_placement(first.clone(), true, placement(Some("drafts"), false))
            .await
            .unwrap();
        let initial = writer
            .set_favorite_with_placement(second.clone(), true, placement(Some("drafts"), false))
            .await
            .unwrap();
        assert_eq!(
            initial.favorites,
            vec![group(
                "work",
                "Work",
                vec![group(
                    "drafts",
                    "Drafts",
                    vec![first.clone().into(), second.clone().into()]
                )]
            )]
        );

        let path = library::favorites_path(dir.path());
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(
            writer
                .set_favorite_with_placement(first.clone(), true, placement(None, false))
                .await
                .unwrap(),
            initial
        );
        assert_eq!(
            writer
                .set_favorite_with_placement(first.clone(), true, placement(Some("drafts"), true))
                .await
                .unwrap(),
            initial
        );
        assert!(matches!(
            writer
                .set_favorite_with_placement(first.clone(), true, placement(Some("missing"), true))
                .await,
            Err(WriterError::Favorites(
                FavoritesError::DestinationUnavailable
            ))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);

        let moved = writer
            .set_favorite_with_placement(first.clone(), true, placement(None, true))
            .await
            .unwrap();
        assert_eq!(
            moved.favorites,
            vec![
                group(
                    "work",
                    "Work",
                    vec![group("drafts", "Drafts", vec![second.into()])]
                ),
                first.into()
            ]
        );
        writer.shutdown().await;
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), moved);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_placement_write_preserves_the_store() {
        use crate::library_writer::WriterError;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        writer
            .organize_favorites(create_group("work", "Work", None))
            .await
            .unwrap();
        let path = library::favorites_path(dir.path());
        let parent = path.parent().unwrap();
        let before = std::fs::read(&path).unwrap();
        let permissions = std::fs::metadata(parent).unwrap().permissions();
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o500)).unwrap();

        let result = writer
            .set_favorite_with_placement(
                FavoriteTarget::Entry {
                    id: "article".into(),
                },
                true,
                Some(FavoritePlacement {
                    parent: Some("work".into()),
                    move_existing: false,
                }),
            )
            .await;

        std::fs::set_permissions(parent, permissions).unwrap();
        assert!(
            matches!(result, Err(WriterError::Favorites(FavoritesError::Io(error))) if error.kind() == std::io::ErrorKind::PermissionDenied)
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn placement_and_destination_removal_use_the_same_writer_lane() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        writer
            .organize_favorites(create_group("work", "Work", None))
            .await
            .unwrap();
        let target = FavoriteTarget::Entry {
            id: "article".into(),
        };
        let (placed, removed) = tokio::join!(
            writer.set_favorite_with_placement(
                target.clone(),
                true,
                Some(FavoritePlacement {
                    parent: Some("work".into()),
                    move_existing: false,
                })
            ),
            writer.organize_favorites(FavoriteEdit::DeleteGroup { id: "work".into() })
        );
        assert!(removed.is_ok());
        let store = Favorites::read(dir.path()).await.unwrap();
        match placed {
            Ok(_) => assert_eq!(store.favorites, vec![target.into()]),
            Err(WriterError::Favorites(FavoritesError::DestinationUnavailable)) => {
                assert!(store.favorites.is_empty())
            }
            other => panic!("unexpected placement result: {other:?}"),
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn groups_move_promote_and_unpin_through_the_serialized_writer() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let target = FavoriteTarget::Entry {
            id: "article".into(),
        };
        writer.set_favorite(target.clone(), true).await.unwrap();
        for (id, parent) in [("outer", None), ("inner", Some("outer"))] {
            writer
                .organize_favorites(FavoriteEdit::CreateGroup {
                    id: id.into(),
                    title: " Research ".into(),
                    parent: parent.map(str::to_owned),
                })
                .await
                .unwrap();
        }
        writer
            .organize_favorites(FavoriteEdit::Move {
                node: FavoriteNodeRef::Target(target.clone()),
                parent: Some("inner".into()),
            })
            .await
            .unwrap();
        writer.set_favorite(target.clone(), true).await.unwrap();
        let path = library::favorites_path(dir.path());
        let before = std::fs::read(&path).unwrap();
        assert!(
            writer
                .organize_favorites(FavoriteEdit::Move {
                    node: FavoriteNodeRef::Group { id: "outer".into() },
                    parent: Some("inner".into())
                })
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(
            writer
                .organize_favorites(FavoriteEdit::CreateGroup {
                    id: "inner".into(),
                    title: "Duplicate ID".into(),
                    parent: None
                })
                .await
                .is_err()
        );
        assert!(
            writer
                .organize_favorites(FavoriteEdit::RenameGroup {
                    id: "inner".into(),
                    title: "  ".into()
                })
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        writer
            .organize_favorites(FavoriteEdit::RenameGroup {
                id: "inner".into(),
                title: " Renamed ".into(),
            })
            .await
            .unwrap();
        writer
            .organize_favorites(FavoriteEdit::DeleteGroup { id: "outer".into() })
            .await
            .unwrap();
        let store = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(store.targets(), vec![target.clone()]);
        assert!(
            matches!(&store.favorites[0], FavoriteNode::Group { id, title, .. } if id == "inner" && title == "Renamed")
        );
        writer.set_favorite(target, false).await.unwrap();
        assert!(
            Favorites::read(dir.path())
                .await
                .unwrap()
                .targets()
                .is_empty()
        );
        writer.shutdown().await;
        assert!(
            Favorites::read(dir.path())
                .await
                .unwrap()
                .targets()
                .is_empty()
        );
    }

    #[test]
    fn removing_groups_promotes_children_in_place_without_changing_other_nodes() {
        let target = |id: &str| FavoriteNode::Target(FavoriteTarget::Entry { id: id.into() });
        let mut favorites = Favorites {
            favorites: vec![
                target("before"),
                FavoriteNode::Group {
                    id: "outer".into(),
                    title: "Group".into(),
                    children: vec![
                        target("first"),
                        FavoriteNode::Group {
                            id: "nested".into(),
                            title: "Group".into(),
                            children: vec![target("second")],
                        },
                        target("last"),
                    ],
                },
                target("after"),
            ],
        };
        favorites
            .edit(FavoriteEdit::DeleteGroup { id: "outer".into() })
            .unwrap();
        assert_eq!(
            favorites.favorites,
            vec![
                target("before"),
                target("first"),
                FavoriteNode::Group {
                    id: "nested".into(),
                    title: "Group".into(),
                    children: vec![target("second")]
                },
                target("last"),
                target("after")
            ]
        );
        favorites
            .edit(FavoriteEdit::DeleteGroup {
                id: "nested".into(),
            })
            .unwrap();
        assert_eq!(
            favorites.favorites,
            ["before", "first", "second", "last", "after"]
                .map(target)
                .to_vec()
        );
    }

    #[tokio::test]
    async fn group_edits_and_flat_favorites_share_one_lane_without_lost_updates() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let mut tasks = vec![];
        for i in 0..12 {
            let writer = writer.clone();
            tasks.push(tokio::spawn(async move {
                writer
                    .organize_favorites(FavoriteEdit::CreateGroup {
                        id: format!("g{i}"),
                        title: format!("Group {i}"),
                        parent: None,
                    })
                    .await
                    .unwrap();
                let target = FavoriteTarget::Topic {
                    id: format!("t{i}"),
                };
                writer.set_favorite(target.clone(), true).await.unwrap();
                writer
                    .organize_favorites(FavoriteEdit::Move {
                        node: FavoriteNodeRef::Target(target),
                        parent: Some(format!("g{i}")),
                    })
                    .await
                    .unwrap();
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        let store = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(store.favorites.len(), 12);
        assert_eq!(store.targets().len(), 12);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn nested_validation_rejects_duplicate_targets_groups_and_excessive_depth() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::favorites_path(dir.path()).parent().unwrap()).unwrap();
        for raw in [
            "favorites: [{type: group, id: g, title: G, children: [{type: entry, id: a}]}, {type: entry, id: a}]",
            "favorites: [{type: group, id: g, title: G, children: [{type: group, id: g, title: G, children: []}]}]",
            "favorites: [{type: group, id: ../g, title: G, children: []}]",
            "favorites: [{type: group, id: g, title: G, children: [], extra: true}]",
        ] {
            std::fs::write(library::favorites_path(dir.path()), raw).unwrap();
            assert!(Favorites::read(dir.path()).await.is_err(), "{raw}");
        }
        let mut nodes = vec![];
        for depth in 0..25 {
            nodes = vec![FavoriteNode::Group {
                id: format!("g{depth}"),
                title: "G".into(),
                children: nodes,
            }];
        }
        assert!(
            Favorites {
                favorites: nodes.clone()
            }
            .serialize()
            .is_err()
        );
        let raw = serde_json::to_string(&Favorites { favorites: nodes }).unwrap();
        std::fs::write(library::favorites_path(dir.path()), raw).unwrap();
        assert!(Favorites::read(dir.path()).await.is_err());
    }

    #[tokio::test]
    async fn site_favorites_normalize_persist_and_isolate_without_entity_files() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(first.path()),
            library::acquire_lock(&LibraryLocation::local(first.path())).unwrap(),
        );
        for hostname in ["Example.COM.", "example.com"] {
            writer
                .set_favorite(
                    FavoriteTarget::Site {
                        hostname: hostname.into(),
                    },
                    true,
                )
                .await
                .unwrap();
        }
        let favorites = Favorites::read(first.path()).await.unwrap();
        assert_eq!(
            favorites.targets(),
            vec![FavoriteTarget::Site {
                hostname: "example.com".into()
            }]
        );
        assert_eq!(
            Favorites::read(second.path()).await.unwrap(),
            Favorites::default()
        );
        assert!(!library::index_path(&LibraryLocation::local(first.path())).exists());
        assert!(
            !library::entry_path(first.path(), "fixture")
                .parent()
                .unwrap()
                .exists()
        );
        for hostname in [
            "",
            "../escape",
            "https://example.com",
            "example.com/path",
            "user@example.com",
            "127.0.0.1",
            "[::1]",
            "bad host",
            "example.com:80",
            "bad%2eexample",
            "-bad.example",
        ] {
            assert!(
                writer
                    .set_favorite(
                        FavoriteTarget::Site {
                            hostname: hostname.into()
                        },
                        true
                    )
                    .await
                    .is_err(),
                "{hostname}"
            );
        }
        assert_eq!(Favorites::read(first.path()).await.unwrap(), favorites);
        writer.shutdown().await;
        assert_eq!(Favorites::read(first.path()).await.unwrap(), favorites);
    }

    #[tokio::test]
    async fn site_identity_with_www_survives_repeated_reads_and_writes() {
        let dir = tempfile::tempdir().unwrap();
        let hostname = crate::site::normalize_site_hostname("https://www.www.example.com/article")
            .unwrap()
            .to_string();
        assert_eq!(hostname, "www.example.com");
        let target = FavoriteTarget::Site { hostname };
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        writer.set_favorite(target.clone(), true).await.unwrap();
        writer
            .set_favorite(
                FavoriteTarget::Site {
                    hostname: "other.example".into(),
                },
                true,
            )
            .await
            .unwrap();
        for _ in 0..3 {
            let favorites = Favorites::read(dir.path()).await.unwrap();
            assert!(favorites.contains(&target));
            std::fs::write(
                library::favorites_path(dir.path()),
                favorites.serialize().unwrap(),
            )
            .unwrap();
        }
        writer.set_favorite(target.clone(), false).await.unwrap();
        assert!(!Favorites::read(dir.path()).await.unwrap().contains(&target));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn concurrent_site_changes_share_the_favorite_lane() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let mut handles = Vec::new();
        for i in 0..12 {
            let writer = writer.clone();
            handles.push(tokio::spawn(async move {
                writer
                    .set_favorite(
                        FavoriteTarget::Site {
                            hostname: format!("site{i}.example"),
                        },
                        true,
                    )
                    .await
                    .unwrap();
            }));
        }
        for handle in handles {
            handle.await.unwrap();
        }
        let favorites = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(favorites.favorites.len(), 12);
        writer
            .set_favorite(
                FavoriteTarget::Site {
                    hostname: "site0.example".into(),
                },
                false,
            )
            .await
            .unwrap();
        assert_eq!(
            Favorites::read(dir.path()).await.unwrap().favorites.len(),
            11
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn site_metadata_rejects_normalized_duplicates_and_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::favorites_path(dir.path()).parent().unwrap()).unwrap();
        for raw in [
            "favorites: [{type: site, hostname: example.com}, {type: site, hostname: EXAMPLE.COM.}]",
            "favorites: [{type: site, id: example.com}]",
            "favorites: [{type: site, hostname: example.com, id: x}]",
            "favorites: [{type: site, hostname: ../escape}]",
        ] {
            std::fs::write(library::favorites_path(dir.path()), raw).unwrap();
            assert!(Favorites::read(dir.path()).await.is_err(), "{raw}");
            assert_eq!(
                std::fs::read_to_string(library::favorites_path(dir.path())).unwrap(),
                raw
            );
        }
    }

    #[tokio::test]
    async fn tag_favorites_store_the_tag_id_and_refuse_unsafe_or_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let id = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
        let tag = FavoriteTarget::Tag { id: id.into() };
        writer.set_favorite(tag.clone(), true).await.unwrap();
        // Pinning twice is a no-op, and the same ID under another type is distinct.
        writer.set_favorite(tag.clone(), true).await.unwrap();
        writer
            .set_favorite(FavoriteTarget::Topic { id: id.into() }, true)
            .await
            .unwrap();
        let raw = std::fs::read_to_string(library::favorites_path(dir.path())).unwrap();
        assert!(raw.contains("type: tag"), "{raw}");
        assert_eq!(
            Favorites::read(dir.path()).await.unwrap().targets(),
            vec![tag.clone(), FavoriteTarget::Topic { id: id.into() }]
        );
        assert!(
            writer
                .set_favorite(FavoriteTarget::Tag { id: "../x".into() }, true)
                .await
                .is_err()
        );
        writer.set_favorite(tag.clone(), false).await.unwrap();
        assert!(!Favorites::read(dir.path()).await.unwrap().contains(&tag));
        for raw in [
            "favorites: [{type: tag, id: a}, {type: tag, id: a}]",
            "favorites: [{type: tag, hostname: a}]",
            "favorites: [{type: tag, id: a, name: x}]",
            "favorites: [{type: tag, id: ../escape}]",
        ] {
            std::fs::write(library::favorites_path(dir.path()), raw).unwrap();
            assert!(Favorites::read(dir.path()).await.is_err(), "{raw}");
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn typed_identity_order_unresolved_targets_and_noop_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let entry = FavoriteTarget::Entry {
            id: "missing".into(),
        };
        let feed = FavoriteTarget::Feed {
            id: "missing".into(),
        };
        writer.set_favorite(entry.clone(), true).await.unwrap();
        writer.set_favorite(feed.clone(), true).await.unwrap();
        let store = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(store.targets(), vec![entry.clone(), feed.clone()]);
        let path = library::favorites_path(dir.path());
        let raw = std::fs::read_to_string(&path).unwrap();
        let commented = format!("# user comment\n{raw}");
        std::fs::write(&path, &commented).unwrap();
        writer.set_favorite(entry.clone(), true).await.unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), commented);
        writer.set_favorite(entry.clone(), false).await.unwrap();
        writer.shutdown().await;
        assert_eq!(
            Favorites::read(dir.path()).await.unwrap().targets(),
            vec![feed]
        );
        assert!(writer.set_favorite(entry, true).await.is_err());
    }

    #[tokio::test]
    async fn restored_articles_resolve_without_cache_and_favorite_changes_leave_content_untouched()
    {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let target = FavoriteTarget::Entry {
            id: "restored".into(),
        };
        writer.set_favorite(target.clone(), true).await.unwrap();
        let favorites = Favorites::read(dir.path()).await.unwrap();
        assert!(favorites.list_entries(dir.path()).await.unwrap().is_empty());
        writer
            .save_article(
                crate::library_writer::Tier::Interactive,
                "restored".into(),
                "https://example.org/restored".into(),
                "Restored title".into(),
                None,
                None,
                None,
                None,
                "User body".into(),
                Default::default(),
            )
            .await
            .unwrap();
        let resolved = favorites.list_entries(dir.path()).await.unwrap();
        assert_eq!(resolved[0].title, "Restored title");
        assert!(resolved[0].is_favorite);
        assert!(!library::index_path(&LibraryLocation::local(dir.path())).exists());
        let path = library::entry_path(dir.path(), "restored");
        let before = std::fs::read(&path).unwrap();
        writer.set_favorite(target, false).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(
            !crate::persistence::entries::read_entry(dir.path(), "restored")
                .await
                .unwrap()
                .is_favorite
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn invalid_stores_and_targets_never_overwrite_membership() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::favorites_path(dir.path()).parent().unwrap()).unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let path = library::favorites_path(dir.path());
        for raw in [
            "favorites: [broken",
            "favorites: [{type: entry, id: ../outside}]",
            "favorites: [{type: entry, id: x}, {type: entry, id: x}]",
            "favorites: [{type: group, id: g, title: ' ' , children: []}]",
            "favorites: [{type: entry, id: x, unexpected: true}]",
            "favorites: &anchor []\ncopy: *anchor",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert!(
                writer
                    .set_favorite(FavoriteTarget::Topic { id: "safe".into() }, true)
                    .await
                    .is_err(),
                "{raw}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        }
        std::fs::write(&path, "favorites: []\n").unwrap();
        for id in ["", "../escape", "a/b", "a\\b", "x\0y"] {
            assert!(
                writer
                    .set_favorite(FavoriteTarget::Entry { id: id.into() }, true)
                    .await
                    .is_err()
            );
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "favorites: []\n");
        writer.shutdown().await;
    }
}
