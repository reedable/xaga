//! The library's ordered pin membership. Entity files and query rows do not own pins.
use noyalib::{ParserConfig, policy::DenyAnchors};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PinTarget {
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

impl PinTarget {
    /// Canonical identity at every persistence/command boundary.
    pub fn normalized(mut self) -> Result<Self, PinsError> {
        self.validate()?;
        if let Self::Site { hostname } = &mut self {
            *hostname =
                crate::site::normalize_pin_hostname(hostname).ok_or(PinsError::InvalidTarget)?;
        }
        Ok(self)
    }

    pub fn validate(&self) -> Result<(), PinsError> {
        match self {
            Self::Site { hostname } => crate::site::normalize_pin_hostname(hostname)
                .map(|_| ())
                .ok_or(PinsError::InvalidTarget),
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
                    Err(PinsError::InvalidTarget)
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
                    Err(PinsError::InvalidTarget)
                }
            }
        }
    }
}

/// Ordered navigation nodes; target identity is independent of group placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PinNode {
    Group {
        id: String,
        title: String,
        children: Vec<PinNode>,
    },
    #[serde(untagged)]
    Target(PinTarget),
}

impl From<PinTarget> for PinNode {
    fn from(target: PinTarget) -> Self {
        Self::Target(target)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum PinEdit {
    CreateGroup {
        id: String,
        title: String,
        parent: Option<String>,
    },
    RenameGroup {
        id: String,
        title: String,
    },
    RemoveGroup {
        id: String,
    },
    Move {
        node: PinNodeRef,
        parent: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PinPlacement {
    pub parent: Option<String>,
    pub move_existing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PinNodeRef {
    Group {
        id: String,
    },
    #[serde(untagged)]
    Target(PinTarget),
}

fn matches_node(node: &PinNode, reference: &PinNodeRef) -> bool {
    match (node, reference) {
        (PinNode::Group { id, .. }, PinNodeRef::Group { id: other }) => id == other,
        (PinNode::Target(target), PinNodeRef::Target(other)) => target == other,
        _ => false,
    }
}

fn container<'a>(
    nodes: &'a mut Vec<PinNode>,
    parent: Option<&str>,
) -> Option<&'a mut Vec<PinNode>> {
    let Some(parent) = parent else {
        return Some(nodes);
    };
    for node in nodes {
        if let PinNode::Group { id, children, .. } = node {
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

fn take_node(nodes: &mut Vec<PinNode>, reference: &PinNodeRef, promote: bool) -> Option<PinNode> {
    if let Some(index) = nodes.iter().position(|node| matches_node(node, reference)) {
        let node = nodes.remove(index);
        if promote {
            if let PinNode::Group { children, .. } = &node {
                nodes.splice(index..index, children.iter().cloned());
            }
        }
        return Some(node);
    }
    for node in nodes {
        if let PinNode::Group { children, .. } = node {
            if let Some(found) = take_node(children, reference, promote) {
                return Some(found);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub pins: Vec<PinNode>,
}

#[derive(Debug, thiserror::Error)]
pub enum PinsError {
    #[error("pin store IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid pin store: {0}")]
    Format(String),
    #[error("invalid pin target")]
    InvalidTarget,
    #[error("shortcut destination unavailable")]
    DestinationUnavailable,
    #[error("duplicate shortcut group path")]
    DuplicateGroupPath(Vec<String>),
}
impl PinsError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::DuplicateGroupPath(_) => "pins:duplicate-group-path",
            Self::DestinationUnavailable => "pins:destination-unavailable",
            _ => "pins:invalid-store",
        }
    }
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::DestinationUnavailable => {
                "This shortcut folder is no longer available. Choose another location."
            }
            _ => "Couldn't read or save Shortcuts.",
        }
    }
}

fn group_paths(nodes: &[PinNode]) -> HashMap<&str, Vec<&str>> {
    fn visit<'a>(
        nodes: &'a [PinNode],
        path: &mut Vec<&'a str>,
        paths: &mut HashMap<&'a str, Vec<&'a str>>,
    ) {
        for node in nodes {
            if let PinNode::Group {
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

impl Pins {
    fn validate(&self) -> Result<(), PinsError> {
        fn visit(
            nodes: &[PinNode],
            depth: usize,
            targets: &mut HashSet<PinTarget>,
            groups: &mut HashSet<String>,
        ) -> Result<(), PinsError> {
            // Strict YAML already bounds structural depth to 64. Bound typed IPC
            // and constructed trees as well, before recursive encoding/traversal.
            if depth > 24 {
                return Err(PinsError::Format("groups exceed 24 levels".into()));
            }
            for node in nodes {
                match node {
                    PinNode::Target(target) => {
                        target.validate()?;
                        if !targets.insert(target.clone()) {
                            return Err(PinsError::Format("duplicate target".into()));
                        }
                    }
                    PinNode::Group {
                        id,
                        title,
                        children,
                    } => {
                        if !crate::persistence::entries::is_safe_id(id)
                            || title.trim().is_empty()
                            || !groups.insert(id.clone())
                        {
                            return Err(PinsError::Format("invalid or duplicate group".into()));
                        }
                        visit(children, depth + 1, targets, groups)?;
                    }
                }
            }
            Ok(())
        }
        visit(&self.pins, 0, &mut HashSet::new(), &mut HashSet::new())
    }

    fn normalize(&mut self) -> Result<(), PinsError> {
        fn visit(nodes: &mut [PinNode]) -> Result<(), PinsError> {
            for node in nodes {
                match node {
                    PinNode::Target(target) => *target = target.clone().normalized()?,
                    PinNode::Group {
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
        visit(&mut self.pins)?;
        self.validate()
    }

    /// Flatten only target references for membership, recovery and cache projection.
    pub fn targets(&self) -> Vec<PinTarget> {
        fn visit(nodes: &[PinNode], result: &mut Vec<PinTarget>) {
            for node in nodes {
                match node {
                    PinNode::Target(target) => result.push(target.clone()),
                    PinNode::Group { children, .. } => visit(children, result),
                }
            }
        }
        let mut targets = Vec::new();
        visit(&self.pins, &mut targets);
        targets
    }

    fn edit(&mut self, edit: PinEdit) -> Result<(), PinsError> {
        let invalid = || PinsError::Format("group or destination unavailable".into());
        match edit {
            PinEdit::CreateGroup { id, title, parent } => {
                container(&mut self.pins, parent.as_deref())
                    .ok_or_else(invalid)?
                    .push(PinNode::Group {
                        id,
                        title,
                        children: vec![],
                    });
            }
            PinEdit::RenameGroup { id, title } => {
                fn rename(nodes: &mut [PinNode], id: &str, title: &str) -> bool {
                    for node in nodes {
                        if let PinNode::Group {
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
                if !rename(&mut self.pins, &id, &title) {
                    return Err(invalid());
                }
            }
            PinEdit::RemoveGroup { id } => {
                take_node(&mut self.pins, &PinNodeRef::Group { id }, true).ok_or_else(invalid)?;
            }
            PinEdit::Move { node, parent } => {
                let node = match node {
                    PinNodeRef::Target(target) => PinNodeRef::Target(target.normalized()?),
                    group => group,
                };
                // Removing first excludes both the group itself and its descendants
                // from valid destinations. An error never reaches the file write.
                let moved = take_node(&mut self.pins, &node, false).ok_or_else(invalid)?;
                container(&mut self.pins, parent.as_deref())
                    .ok_or_else(invalid)?
                    .push(moved);
            }
        }
        self.normalize()
    }

    pub(crate) async fn organize(
        dir: &Path,
        edit: PinEdit,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, PinsError> {
        let mut store = Self::read(dir).await?;
        if matches!(
            &edit,
            PinEdit::Move {
                node: PinNodeRef::Target(_),
                ..
            }
        ) {
            store.edit(edit)?;
        } else {
            let mut updated = store.clone();
            let edited_group = match &edit {
                PinEdit::CreateGroup { id, .. }
                | PinEdit::RenameGroup { id, .. }
                | PinEdit::Move {
                    node: PinNodeRef::Group { id },
                    ..
                } => Some(id.clone()),
                _ => None,
            };
            updated.edit(edit)?;
            let previous = group_paths(&store.pins);
            let current = group_paths(&updated.pins);
            let mut first_at_path = HashMap::new();
            for (id, path) in &current {
                if let Some(first_id) = first_at_path.insert(path, *id) {
                    // A collision is grandfathered only if the same groups already
                    // shared a path before the edit and neither is the edited group.
                    if previous.get(*id) != previous.get(first_id)
                        || edited_group.as_deref() == Some(*id)
                        || edited_group.as_deref() == Some(first_id)
                    {
                        return Err(PinsError::DuplicateGroupPath(
                            path.iter().map(|title| (*title).to_owned()).collect(),
                        ));
                    }
                }
            }
            store = updated;
        }
        let yaml = store.serialize()?;
        crate::fs::write_atomic_async(crate::library::pins_path(dir), yaml.into_bytes(), token)
            .await?;
        Ok(store)
    }

    /// Validated encoding shared with the explicit offline converter.
    pub fn serialize(&self) -> Result<String, PinsError> {
        let mut normalized = self.clone();
        normalized.normalize()?;
        let yaml = noyalib::to_string_with_config(
            &normalized,
            &noyalib::SerializerConfig::new().block_scalars(false),
        )
        .map_err(|error| PinsError::Format(error.to_string()))?;
        if yaml.len() > 12 * 1024 * 1024 {
            return Err(PinsError::Format("store exceeds 12 MiB".into()));
        }
        Ok(yaml)
    }
    /// Missing stores are empty. Malformed stores fail closed before any mutation.
    pub async fn read(dir: &Path) -> Result<Self, PinsError> {
        use tokio::io::AsyncReadExt;
        let file = match tokio::fs::File::open(crate::library::pins_path(dir)).await {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(12 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() > 12 * 1024 * 1024 {
            return Err(PinsError::Format("store exceeds 12 MiB".into()));
        }
        let raw = std::str::from_utf8(&bytes).map_err(|e| PinsError::Format(e.to_string()))?;
        let mut store: Self =
            noyalib::from_str_with_config(raw, &ParserConfig::strict().with_policy(DenyAnchors))
                .map_err(|e| PinsError::Format(e.to_string()))?;
        store.normalize()?;
        Ok(store)
    }

    /// Read the visible shortcut tree, excluding Articles whose saved files are in Trash.
    pub async fn read_visible(dir: &Path) -> Result<Self, PinsError> {
        let mut store = Self::read(dir).await?;
        let mut hidden = std::collections::HashSet::new();
        for target in store.targets() {
            if let PinTarget::Entry { id } = target
                && crate::library::trash::find_entry_path(dir, &id)
                    .await
                    .map_err(std::io::Error::other)?
                    .is_some()
            {
                hidden.insert(id);
            }
        }
        remove_entry_targets(&mut store.pins, &hidden);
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
            if let PinTarget::Entry { id } = target {
                match read_entry_metadata(dir, id).await {
                    Ok(mut entry) => {
                        entry.is_pinned = true;
                        entries.push(entry);
                    }
                    Err(EntryError::NotFound) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(entries)
    }

    pub fn contains(&self, target: &PinTarget) -> bool {
        self.targets().contains(target)
    }

    /// Replace pins on the two merged tags with one pin on the survivor. Where both
    /// were pinned, the destination's pin keeps its place and the other is removed.
    /// Repeating the replacement changes nothing, so recovery can resume it.
    fn merge_tags(&mut self, source: &str, destination: &str, survivor: &str) {
        fn visit(
            nodes: &mut Vec<PinNode>,
            merged: [&PinTarget; 2],
            keep: &PinTarget,
            survivor: &PinTarget,
        ) {
            nodes.retain_mut(|node| match node {
                PinNode::Target(target) if merged.contains(&&*target) => {
                    let kept = target == keep;
                    if kept {
                        *target = survivor.clone();
                    }
                    kept
                }
                PinNode::Group { children, .. } => {
                    visit(children, merged, keep, survivor);
                    true
                }
                _ => true,
            });
        }
        let tag = |id: &str| PinTarget::Tag { id: id.into() };
        let (source, destination, survivor) = (tag(source), tag(destination), tag(survivor));
        let keep = if self.contains(&destination) {
            &destination
        } else {
            &source
        };
        visit(&mut self.pins, [&source, &destination], keep, &survivor);
    }

    /// The final step of a tag merge, run before the transition is retired.
    pub(crate) async fn merge_tag_pins(
        dir: &Path,
        source: &str,
        destination: &str,
        survivor: &str,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, PinsError> {
        let mut store = Self::read(dir).await?;
        let before = store.clone();
        store.merge_tags(source, destination, survivor);
        if store != before {
            let yaml = store.serialize()?;
            crate::fs::write_atomic_async(crate::library::pins_path(dir), yaml.into_bytes(), token)
                .await?;
        }
        Ok(store)
    }

    pub(crate) async fn remove_deleted_entries(
        dir: &Path,
        ids: &std::collections::HashSet<String>,
        token: crate::library_writer::WriteToken,
    ) -> Result<(), PinsError> {
        let mut store = Self::read(dir).await?;
        if store
            .targets()
            .iter()
            .any(|target| matches!(target, PinTarget::Entry { id } if ids.contains(id)))
        {
            remove_entry_targets(&mut store.pins, ids);
            let yaml = store.serialize()?;
            crate::fs::write_atomic_async(crate::library::pins_path(dir), yaml.into_bytes(), token)
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn set(
        dir: &Path,
        target: PinTarget,
        pinned: bool,
        placement: Option<PinPlacement>,
        token: crate::library_writer::WriteToken,
    ) -> Result<Self, PinsError> {
        let target = target.normalized()?;
        if let PinTarget::Entry { id } = &target {
            crate::persistence::entries::require_active_destination(dir, id)
                .await
                .map_err(std::io::Error::other)?;
        }
        let mut store = Self::read(dir).await?;
        let reference = PinNodeRef::Target(target.clone());
        if pinned {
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
            let unavailable = || PinsError::DestinationUnavailable;
            let destination = container(&mut store.pins, parent).ok_or_else(unavailable)?;
            if destination
                .iter()
                .any(|node| matches_node(node, &reference))
            {
                return Ok(store);
            }
            take_node(&mut store.pins, &reference, false);
            container(&mut store.pins, parent)
                .ok_or_else(unavailable)?
                .push(target.into());
        } else if take_node(&mut store.pins, &reference, false).is_none() {
            return Ok(store);
        }
        let yaml = store.serialize()?;
        crate::fs::write_atomic_async(crate::library::pins_path(dir), yaml.into_bytes(), token)
            .await?;
        Ok(store)
    }
}

fn remove_entry_targets(nodes: &mut Vec<PinNode>, ids: &std::collections::HashSet<String>) {
    nodes.retain_mut(|node| match node {
        PinNode::Target(PinTarget::Entry { id }) => !ids.contains(id),
        PinNode::Group { children, .. } => {
            remove_entry_targets(children, ids);
            true
        }
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library, library_writer::LibraryWriter};

    fn group(id: &str, title: &str, children: Vec<PinNode>) -> PinNode {
        PinNode::Group {
            id: id.into(),
            title: title.into(),
            children,
        }
    }

    fn create_group(id: &str, title: &str, parent: Option<&str>) -> PinEdit {
        PinEdit::CreateGroup {
            id: id.into(),
            title: title.into(),
            parent: parent.map(str::to_owned),
        }
    }

    fn rename_group(id: &str, title: &str) -> PinEdit {
        PinEdit::RenameGroup {
            id: id.into(),
            title: title.into(),
        }
    }

    fn move_group(id: &str, parent: Option<&str>) -> PinEdit {
        PinEdit::Move {
            node: PinNodeRef::Group { id: id.into() },
            parent: parent.map(str::to_owned),
        }
    }

    #[tokio::test]
    async fn group_path_conflicts_are_checked_without_rewriting_legacy_duplicates() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(dir.path()).unwrap();
        let path = library::pins_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let legacy = Pins {
            pins: vec![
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
        assert_eq!(Pins::read(dir.path()).await.unwrap(), legacy);
        let writer = LibraryWriter::start(dir.path().into(), lock);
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
                PinEdit::RemoveGroup {
                    id: "drafts".into(),
                },
                vec!["Work", "Research"],
            ),
        ] {
            let error = writer.organize_pins(edit).await.unwrap_err();
            assert!(
                matches!(error, WriterError::Pins(PinsError::DuplicateGroupPath(path)) if path == expected)
            );
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        writer
            .organize_pins(create_group("slash", "Work / Research", None))
            .await
            .unwrap();
        writer
            .organize_pins(rename_group("work", "Projects"))
            .await
            .unwrap();
        writer
            .organize_pins(move_group("work", Some("personal")))
            .await
            .unwrap();
        writer
            .organize_pins(rename_group("first", "Notes"))
            .await
            .unwrap();
        writer
            .organize_pins(move_group("second", Some("work")))
            .await
            .unwrap();
        assert!(matches!(
            writer.organize_pins(PinEdit::RemoveGroup { id: "work".into() }).await,
            Err(WriterError::Pins(PinsError::DuplicateGroupPath(path))) if path == ["Personal", "Research"]
        ));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn concurrent_group_creates_cannot_save_the_same_path() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let (first, second) = tokio::join!(
            writer.organize_pins(create_group("first", "Research", None)),
            writer.organize_pins(create_group("second", "Research", None))
        );
        let (saved, rejected) = match (first, second) {
            (Ok(saved), Err(rejected)) | (Err(rejected), Ok(saved)) => (saved, rejected),
            outcomes => panic!("expected one successful write, got {outcomes:?}"),
        };
        assert!(
            matches!(rejected, WriterError::Pins(PinsError::DuplicateGroupPath(path)) if path == ["Research"])
        );
        assert_eq!(Pins::read(dir.path()).await.unwrap(), saved);
        assert_eq!(saved.pins.len(), 1);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn placement_appends_once_and_preserves_same_folder_order() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        writer
            .organize_pins(create_group("work", "Work", None))
            .await
            .unwrap();
        writer
            .organize_pins(create_group("drafts", "Drafts", Some("work")))
            .await
            .unwrap();

        let first = PinTarget::Entry { id: "first".into() };
        let second = PinTarget::Entry {
            id: "second".into(),
        };
        let placement = |parent: Option<&str>, move_existing| {
            Some(PinPlacement {
                parent: parent.map(str::to_owned),
                move_existing,
            })
        };
        writer
            .set_pin_with_placement(first.clone(), true, placement(Some("drafts"), false))
            .await
            .unwrap();
        let initial = writer
            .set_pin_with_placement(second.clone(), true, placement(Some("drafts"), false))
            .await
            .unwrap();
        assert_eq!(
            initial.pins,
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

        let path = library::pins_path(dir.path());
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(
            writer
                .set_pin_with_placement(first.clone(), true, placement(None, false))
                .await
                .unwrap(),
            initial
        );
        assert_eq!(
            writer
                .set_pin_with_placement(first.clone(), true, placement(Some("drafts"), true))
                .await
                .unwrap(),
            initial
        );
        assert!(matches!(
            writer
                .set_pin_with_placement(first.clone(), true, placement(Some("missing"), true))
                .await,
            Err(WriterError::Pins(PinsError::DestinationUnavailable))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);

        let moved = writer
            .set_pin_with_placement(first.clone(), true, placement(None, true))
            .await
            .unwrap();
        assert_eq!(
            moved.pins,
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
        assert_eq!(Pins::read(dir.path()).await.unwrap(), moved);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_placement_write_preserves_the_store() {
        use crate::library_writer::WriterError;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        writer
            .organize_pins(create_group("work", "Work", None))
            .await
            .unwrap();
        let path = library::pins_path(dir.path());
        let parent = path.parent().unwrap();
        let before = std::fs::read(&path).unwrap();
        let permissions = std::fs::metadata(parent).unwrap().permissions();
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o500)).unwrap();

        let result = writer
            .set_pin_with_placement(
                PinTarget::Entry {
                    id: "article".into(),
                },
                true,
                Some(PinPlacement {
                    parent: Some("work".into()),
                    move_existing: false,
                }),
            )
            .await;

        std::fs::set_permissions(parent, permissions).unwrap();
        assert!(
            matches!(result, Err(WriterError::Pins(PinsError::Io(error))) if error.kind() == std::io::ErrorKind::PermissionDenied)
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn placement_and_destination_removal_use_the_same_writer_lane() {
        use crate::library_writer::WriterError;

        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        writer
            .organize_pins(create_group("work", "Work", None))
            .await
            .unwrap();
        let target = PinTarget::Entry {
            id: "article".into(),
        };
        let (placed, removed) = tokio::join!(
            writer.set_pin_with_placement(
                target.clone(),
                true,
                Some(PinPlacement {
                    parent: Some("work".into()),
                    move_existing: false,
                })
            ),
            writer.organize_pins(PinEdit::RemoveGroup { id: "work".into() })
        );
        assert!(removed.is_ok());
        let store = Pins::read(dir.path()).await.unwrap();
        match placed {
            Ok(_) => assert_eq!(store.pins, vec![target.into()]),
            Err(WriterError::Pins(PinsError::DestinationUnavailable)) => {
                assert!(store.pins.is_empty())
            }
            other => panic!("unexpected placement result: {other:?}"),
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn groups_move_promote_and_unpin_through_the_serialized_writer() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let target = PinTarget::Entry {
            id: "article".into(),
        };
        writer.set_pin(target.clone(), true).await.unwrap();
        for (id, parent) in [("outer", None), ("inner", Some("outer"))] {
            writer
                .organize_pins(PinEdit::CreateGroup {
                    id: id.into(),
                    title: " Research ".into(),
                    parent: parent.map(str::to_owned),
                })
                .await
                .unwrap();
        }
        writer
            .organize_pins(PinEdit::Move {
                node: PinNodeRef::Target(target.clone()),
                parent: Some("inner".into()),
            })
            .await
            .unwrap();
        writer.set_pin(target.clone(), true).await.unwrap();
        let path = library::pins_path(dir.path());
        let before = std::fs::read(&path).unwrap();
        assert!(
            writer
                .organize_pins(PinEdit::Move {
                    node: PinNodeRef::Group { id: "outer".into() },
                    parent: Some("inner".into())
                })
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(
            writer
                .organize_pins(PinEdit::CreateGroup {
                    id: "inner".into(),
                    title: "Duplicate ID".into(),
                    parent: None
                })
                .await
                .is_err()
        );
        assert!(
            writer
                .organize_pins(PinEdit::RenameGroup {
                    id: "inner".into(),
                    title: "  ".into()
                })
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        writer
            .organize_pins(PinEdit::RenameGroup {
                id: "inner".into(),
                title: " Renamed ".into(),
            })
            .await
            .unwrap();
        writer
            .organize_pins(PinEdit::RemoveGroup { id: "outer".into() })
            .await
            .unwrap();
        let store = Pins::read(dir.path()).await.unwrap();
        assert_eq!(store.targets(), vec![target.clone()]);
        assert!(
            matches!(&store.pins[0], PinNode::Group { id, title, .. } if id == "inner" && title == "Renamed")
        );
        writer.set_pin(target, false).await.unwrap();
        assert!(Pins::read(dir.path()).await.unwrap().targets().is_empty());
        writer.shutdown().await;
        assert!(Pins::read(dir.path()).await.unwrap().targets().is_empty());
    }

    #[test]
    fn removing_groups_promotes_children_in_place_without_changing_other_nodes() {
        let target = |id: &str| PinNode::Target(PinTarget::Entry { id: id.into() });
        let mut pins = Pins {
            pins: vec![
                target("before"),
                PinNode::Group {
                    id: "outer".into(),
                    title: "Group".into(),
                    children: vec![
                        target("first"),
                        PinNode::Group {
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
        pins.edit(PinEdit::RemoveGroup { id: "outer".into() })
            .unwrap();
        assert_eq!(
            pins.pins,
            vec![
                target("before"),
                target("first"),
                PinNode::Group {
                    id: "nested".into(),
                    title: "Group".into(),
                    children: vec![target("second")]
                },
                target("last"),
                target("after")
            ]
        );
        pins.edit(PinEdit::RemoveGroup {
            id: "nested".into(),
        })
        .unwrap();
        assert_eq!(
            pins.pins,
            ["before", "first", "second", "last", "after"]
                .map(target)
                .to_vec()
        );
    }

    #[tokio::test]
    async fn group_edits_and_flat_pins_share_one_lane_without_lost_updates() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let mut tasks = vec![];
        for i in 0..12 {
            let writer = writer.clone();
            tasks.push(tokio::spawn(async move {
                writer
                    .organize_pins(PinEdit::CreateGroup {
                        id: format!("g{i}"),
                        title: format!("Group {i}"),
                        parent: None,
                    })
                    .await
                    .unwrap();
                let target = PinTarget::Topic {
                    id: format!("t{i}"),
                };
                writer.set_pin(target.clone(), true).await.unwrap();
                writer
                    .organize_pins(PinEdit::Move {
                        node: PinNodeRef::Target(target),
                        parent: Some(format!("g{i}")),
                    })
                    .await
                    .unwrap();
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        let store = Pins::read(dir.path()).await.unwrap();
        assert_eq!(store.pins.len(), 12);
        assert_eq!(store.targets().len(), 12);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn nested_validation_rejects_duplicate_targets_groups_and_excessive_depth() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::pins_path(dir.path()).parent().unwrap()).unwrap();
        for raw in [
            "pins: [{type: group, id: g, title: G, children: [{type: entry, id: a}]}, {type: entry, id: a}]",
            "pins: [{type: group, id: g, title: G, children: [{type: group, id: g, title: G, children: []}]}]",
            "pins: [{type: group, id: ../g, title: G, children: []}]",
            "pins: [{type: group, id: g, title: G, children: [], extra: true}]",
        ] {
            std::fs::write(library::pins_path(dir.path()), raw).unwrap();
            assert!(Pins::read(dir.path()).await.is_err(), "{raw}");
        }
        let mut nodes = vec![];
        for depth in 0..25 {
            nodes = vec![PinNode::Group {
                id: format!("g{depth}"),
                title: "G".into(),
                children: nodes,
            }];
        }
        assert!(
            Pins {
                pins: nodes.clone()
            }
            .serialize()
            .is_err()
        );
        let raw = serde_json::to_string(&Pins { pins: nodes }).unwrap();
        std::fs::write(library::pins_path(dir.path()), raw).unwrap();
        assert!(Pins::read(dir.path()).await.is_err());
    }

    #[tokio::test]
    async fn site_pins_normalize_persist_and_isolate_without_entity_files() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            first.path().into(),
            library::acquire_lock(first.path()).unwrap(),
        );
        for hostname in ["Example.COM.", "example.com"] {
            writer
                .set_pin(
                    PinTarget::Site {
                        hostname: hostname.into(),
                    },
                    true,
                )
                .await
                .unwrap();
        }
        let pins = Pins::read(first.path()).await.unwrap();
        assert_eq!(
            pins.targets(),
            vec![PinTarget::Site {
                hostname: "example.com".into()
            }]
        );
        assert_eq!(Pins::read(second.path()).await.unwrap(), Pins::default());
        assert!(!library::index_path(first.path()).exists());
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
                    .set_pin(
                        PinTarget::Site {
                            hostname: hostname.into()
                        },
                        true
                    )
                    .await
                    .is_err(),
                "{hostname}"
            );
        }
        assert_eq!(Pins::read(first.path()).await.unwrap(), pins);
        writer.shutdown().await;
        assert_eq!(Pins::read(first.path()).await.unwrap(), pins);
    }

    #[tokio::test]
    async fn site_identity_with_www_survives_repeated_reads_and_writes() {
        let dir = tempfile::tempdir().unwrap();
        let hostname = crate::site::normalize_site_hostname("https://www.www.example.com/article")
            .unwrap()
            .to_string();
        assert_eq!(hostname, "www.example.com");
        let target = PinTarget::Site { hostname };
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        writer.set_pin(target.clone(), true).await.unwrap();
        writer
            .set_pin(
                PinTarget::Site {
                    hostname: "other.example".into(),
                },
                true,
            )
            .await
            .unwrap();
        for _ in 0..3 {
            let pins = Pins::read(dir.path()).await.unwrap();
            assert!(pins.contains(&target));
            std::fs::write(library::pins_path(dir.path()), pins.serialize().unwrap()).unwrap();
        }
        writer.set_pin(target.clone(), false).await.unwrap();
        assert!(!Pins::read(dir.path()).await.unwrap().contains(&target));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn concurrent_site_changes_share_the_pin_lane() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let mut handles = Vec::new();
        for i in 0..12 {
            let writer = writer.clone();
            handles.push(tokio::spawn(async move {
                writer
                    .set_pin(
                        PinTarget::Site {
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
        let pins = Pins::read(dir.path()).await.unwrap();
        assert_eq!(pins.pins.len(), 12);
        writer
            .set_pin(
                PinTarget::Site {
                    hostname: "site0.example".into(),
                },
                false,
            )
            .await
            .unwrap();
        assert_eq!(Pins::read(dir.path()).await.unwrap().pins.len(), 11);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn site_metadata_rejects_normalized_duplicates_and_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::pins_path(dir.path()).parent().unwrap()).unwrap();
        for raw in [
            "pins: [{type: site, hostname: example.com}, {type: site, hostname: EXAMPLE.COM.}]",
            "pins: [{type: site, id: example.com}]",
            "pins: [{type: site, hostname: example.com, id: x}]",
            "pins: [{type: site, hostname: ../escape}]",
        ] {
            std::fs::write(library::pins_path(dir.path()), raw).unwrap();
            assert!(Pins::read(dir.path()).await.is_err(), "{raw}");
            assert_eq!(
                std::fs::read_to_string(library::pins_path(dir.path())).unwrap(),
                raw
            );
        }
    }

    #[tokio::test]
    async fn tag_pins_store_the_tag_id_and_refuse_unsafe_or_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let id = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
        let tag = PinTarget::Tag { id: id.into() };
        writer.set_pin(tag.clone(), true).await.unwrap();
        // Pinning twice is a no-op, and the same ID under another type is distinct.
        writer.set_pin(tag.clone(), true).await.unwrap();
        writer
            .set_pin(PinTarget::Topic { id: id.into() }, true)
            .await
            .unwrap();
        let raw = std::fs::read_to_string(library::pins_path(dir.path())).unwrap();
        assert!(raw.contains("type: tag"), "{raw}");
        assert_eq!(
            Pins::read(dir.path()).await.unwrap().targets(),
            vec![tag.clone(), PinTarget::Topic { id: id.into() }]
        );
        assert!(
            writer
                .set_pin(PinTarget::Tag { id: "../x".into() }, true)
                .await
                .is_err()
        );
        writer.set_pin(tag.clone(), false).await.unwrap();
        assert!(!Pins::read(dir.path()).await.unwrap().contains(&tag));
        for raw in [
            "pins: [{type: tag, id: a}, {type: tag, id: a}]",
            "pins: [{type: tag, hostname: a}]",
            "pins: [{type: tag, id: a, name: x}]",
            "pins: [{type: tag, id: ../escape}]",
        ] {
            std::fs::write(library::pins_path(dir.path()), raw).unwrap();
            assert!(Pins::read(dir.path()).await.is_err(), "{raw}");
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn typed_identity_order_unresolved_targets_and_noop_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let entry = PinTarget::Entry {
            id: "missing".into(),
        };
        let feed = PinTarget::Feed {
            id: "missing".into(),
        };
        writer.set_pin(entry.clone(), true).await.unwrap();
        writer.set_pin(feed.clone(), true).await.unwrap();
        let store = Pins::read(dir.path()).await.unwrap();
        assert_eq!(store.targets(), vec![entry.clone(), feed.clone()]);
        let path = library::pins_path(dir.path());
        let raw = std::fs::read_to_string(&path).unwrap();
        let commented = format!("# user comment\n{raw}");
        std::fs::write(&path, &commented).unwrap();
        writer.set_pin(entry.clone(), true).await.unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), commented);
        writer.set_pin(entry.clone(), false).await.unwrap();
        writer.shutdown().await;
        assert_eq!(Pins::read(dir.path()).await.unwrap().targets(), vec![feed]);
        assert!(writer.set_pin(entry, true).await.is_err());
    }

    #[tokio::test]
    async fn restored_articles_resolve_without_cache_and_pin_changes_leave_content_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let target = PinTarget::Entry {
            id: "restored".into(),
        };
        writer.set_pin(target.clone(), true).await.unwrap();
        let pins = Pins::read(dir.path()).await.unwrap();
        assert!(pins.list_entries(dir.path()).await.unwrap().is_empty());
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
        let resolved = pins.list_entries(dir.path()).await.unwrap();
        assert_eq!(resolved[0].title, "Restored title");
        assert!(resolved[0].is_pinned);
        assert!(!library::index_path(dir.path()).exists());
        let path = library::entry_path(dir.path(), "restored");
        let before = std::fs::read(&path).unwrap();
        writer.set_pin(target, false).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(
            !crate::persistence::entries::read_entry(dir.path(), "restored")
                .await
                .unwrap()
                .is_pinned
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn invalid_stores_and_targets_never_overwrite_membership() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(library::pins_path(dir.path()).parent().unwrap()).unwrap();
        let writer = LibraryWriter::start(
            dir.path().into(),
            library::acquire_lock(dir.path()).unwrap(),
        );
        let path = library::pins_path(dir.path());
        for raw in [
            "pins: [broken",
            "pins: [{type: entry, id: ../outside}]",
            "pins: [{type: entry, id: x}, {type: entry, id: x}]",
            "pins: [{type: group, id: g, title: ' ' , children: []}]",
            "pins: [{type: entry, id: x, unexpected: true}]",
            "pins: &anchor []\ncopy: *anchor",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert!(
                writer
                    .set_pin(PinTarget::Topic { id: "safe".into() }, true)
                    .await
                    .is_err(),
                "{raw}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        }
        std::fs::write(&path, "pins: []\n").unwrap();
        for id in ["", "../escape", "a/b", "a\\b", "x\0y"] {
            assert!(
                writer
                    .set_pin(PinTarget::Entry { id: id.into() }, true)
                    .await
                    .is_err()
            );
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pins: []\n");
        writer.shutdown().await;
    }
}
