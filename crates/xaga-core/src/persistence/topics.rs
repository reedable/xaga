use std::path::Path;

use chrono::Utc;
use thiserror::Error;

use crate::{
    library_writer::WriteToken,
    md::{Markdown, md_to_topic},
    types::{Reference, Topic},
};

#[derive(Debug, Error)]
pub enum TopicsError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("document changed outside Xaga")]
    ExternalEdit,
    #[error("Topic not found")]
    NotFound,
    #[error("malformed frontmatter: {0}")]
    Malformed(#[from] crate::md::MdError),
    #[error("file too large (max {max_bytes} bytes)")]
    TooLarge { max_bytes: u64 },
}

impl From<crate::fs::ReadMdError> for TopicsError {
    fn from(e: crate::fs::ReadMdError) -> Self {
        match e {
            crate::fs::ReadMdError::TooLarge { max_bytes } => TopicsError::TooLarge { max_bytes },
            crate::fs::ReadMdError::Io(e) => TopicsError::Io(e),
        }
    }
}

impl TopicsError {
    /// Stable code the UI matches on — mirrored in `src/platform/errors.ts`.
    pub fn code(&self) -> &'static str {
        match self {
            TopicsError::ExternalEdit => "topic:external-edit",
            TopicsError::Io(_) => "topic:io",
            TopicsError::NotFound => "topic:not-found",
            TopicsError::Malformed(_) => "topic:malformed",
            TopicsError::TooLarge { .. } => "topic:too-large",
        }
    }

    /// User-safe message. Full detail stays in `Display`.
    pub fn user_message(&self) -> &'static str {
        match self {
            TopicsError::ExternalEdit => {
                "This topic changed outside Xaga. Your change wasn’t saved."
            }
            TopicsError::Io(_) => "Couldn't read or write this topic.",
            TopicsError::NotFound => "This topic could not be found.",
            TopicsError::Malformed(_) => "This topic's file is malformed and couldn't be read.",
            TopicsError::TooLarge { .. } => "This topic's file is too large to open.",
        }
    }
}

fn validate_lookup(id: &str) -> Result<(), TopicsError> {
    if !super::entries::is_safe_id(id) {
        return Err(crate::md::MdError::Frontmatter("invalid lookup identity".into()).into());
    }
    Ok(())
}

async fn require_writable_member(library: &Path, member: &Reference) -> Result<(), TopicsError> {
    let article_id = match member {
        Reference::Entry { id } => Some(id),
        Reference::Annotation { article_id, .. } => article_id.as_ref(),
        Reference::Note { .. } => None,
    };
    if let Some(id) = article_id {
        super::entries::require_active_destination(library, id)
            .await
            .map_err(std::io::Error::other)?;
    }
    Ok(())
}

/// Creates or updates a topic at `topics/{id}.md`.
/// Preserves the original `created_at` if the file already exists.
/// Always sets `updated_at` to the current UTC time.
pub(crate) async fn save_topic(
    library_dir: &Path,
    id: &str,
    title: &str,
    description: &str,
    threshold: Option<f32>,
    entities: Vec<Reference>,
    _token: WriteToken,
) -> Result<Topic, TopicsError> {
    validate_lookup(id)?;
    let path = crate::library::topic_path(library_dir, id);
    let snapshot = super::documents::read_snapshot(&path)
        .await
        .map_err(document_error)?;
    let previous = snapshot
        .as_deref()
        .map(|raw| crate::md::parse_indexed(raw, &path))
        .transpose()?
        .map(|(fm, _)| fm.entities)
        .unwrap_or_default();
    let previous_ids: std::collections::HashSet<_> = previous.iter().map(Reference::id).collect();
    for member in entities
        .iter()
        .filter(|member| !previous_ids.contains(member.id()))
    {
        require_writable_member(library_dir, member).await?;
    }
    save_topic_from_snapshot(
        library_dir,
        id,
        title,
        description,
        threshold,
        entities,
        snapshot,
        _token,
    )
    .await
}

pub(crate) async fn edit_topic_meta(
    library_dir: &Path,
    id: &str,
    title: &str,
    description: &str,
    threshold: Option<f32>,
    token: WriteToken,
) -> Result<Topic, TopicsError> {
    validate_lookup(id)?;
    let path = crate::library::topic_path(library_dir, id);
    let snapshot = crate::fs::read_md_capped(&path).await?;
    let entities = crate::md::parse_indexed(&snapshot, &path)?.0.entities;
    save_topic_from_snapshot(
        library_dir,
        id,
        title,
        description,
        threshold,
        entities,
        Some(snapshot),
        token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn save_topic_from_snapshot(
    library_dir: &Path,
    id: &str,
    title: &str,
    description: &str,
    threshold: Option<f32>,
    entities: Vec<Reference>,
    snapshot: Option<String>,
    token: WriteToken,
) -> Result<Topic, TopicsError> {
    let path = crate::library::topic_path(library_dir, id);
    let created_at = match snapshot.as_deref() {
        Some(raw) => crate::md::parse_indexed(raw, &path)?.0.created_at,
        None => Utc::now().to_rfc3339(),
    };
    let is_pinned = crate::pins::Pins::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::pins::PinTarget::Topic { id: id.into() });

    let updated_at = Utc::now().to_rfc3339();

    let stored_members = crate::md::serialize_references(&entities)?;
    let topic = Topic {
        id: id.to_string(),
        title: title.to_string(),
        created_at,
        updated_at: Some(updated_at),
        description: Some(description.to_string()),
        threshold,
        is_pinned,
        entry_count: 0,
        unread_count: 0,
        members: entities,
    };
    let mut updates = vec![
        ("title", serde_json::json!(title)),
        ("updated", serde_json::json!(topic.updated_at)),
        ("summary", serde_json::json!(description)),
        ("threshold", serde_json::json!(threshold)),
        ("items", stored_members),
    ];
    if snapshot.is_none() {
        updates.push(("id", serde_json::json!(id)));
        updates.push(("created", serde_json::json!(topic.created_at)));
    }
    super::documents::upsert_from_snapshot(&path, &updates, None, snapshot, token)
        .await
        .map_err(document_error)?;
    Ok(topic)
}

/// Returns the topic for the given id.
pub async fn read_topic(library_dir: &Path, id: &str) -> Result<Topic, TopicsError> {
    read_topic_with_writer(library_dir, id, None).await
}

/// Read with optional serialized identity repair; no writer means no storage mutation.
pub async fn read_topic_with_writer(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Topic, TopicsError> {
    validate_lookup(id)?;
    let path = crate::library::topic_path(library_dir, id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = super::identity::read_markdown(&path, writer, super::identity::Record::Topic)
        .await
        .map_err(document_error)?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    let mut topic = md_to_topic(Markdown {
        id: crate::util::entity_id(&path),
        fm,
        body,
    });
    topic.is_pinned = crate::pins::Pins::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::pins::PinTarget::Topic { id: id.into() });
    Ok(topic)
}

/// Returns the member references stored in a topic's `.md` `items:` list.
pub async fn read_topic_entities(
    library_dir: &Path,
    id: &str,
) -> Result<Vec<Reference>, TopicsError> {
    validate_lookup(id)?;
    let path = crate::library::topic_path(library_dir, id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, _body) = crate::md::parse_indexed(&raw, &path)?;
    Ok(fm.entities)
}

/// Deletes the topic file for the given id.
pub(crate) async fn delete_topic(
    library_dir: &Path,
    id: &str,
    token: WriteToken,
) -> Result<(), TopicsError> {
    validate_lookup(id)?;
    let path = crate::library::topic_path(library_dir, id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::fs::read_md_capped(&path).await?;
    crate::md::parse_indexed(&raw, &path)?;
    token.ensure_owned()?;
    tokio::fs::remove_file(&path).await?;
    Ok(())
}

/// Returns all topics, sorted by id.
pub async fn list_topics(library_dir: &Path) -> Result<Vec<Topic>, TopicsError> {
    list_topics_with_writer(library_dir, None).await
}

pub async fn list_topics_with_writer(
    library_dir: &Path,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Vec<Topic>, TopicsError> {
    let topics_dir = crate::library::topics_dir(library_dir);
    let mut topics: Vec<Topic> = Vec::new();

    // for_each_md handles the missing dir and skips any file that fails to read or parse.
    super::walk::for_each_md_with_writer(
        &topics_dir,
        &md_to_topic,
        |t| topics.push(t),
        writer,
        super::identity::Record::Topic,
        "Topic discovery",
    )
    .await;

    let pins = crate::pins::Pins::read(library_dir)
        .await
        .map_err(std::io::Error::other)?;
    let pin_targets: std::collections::HashSet<_> = pins.targets().into_iter().collect();
    for topic in &mut topics {
        topic.is_pinned = pin_targets.contains(&crate::pins::PinTarget::Topic {
            id: topic.id.clone(),
        });
    }
    topics.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(topics)
}

/// Appends a member reference to the topic. No-op if already present.
pub(crate) async fn add_topic_entity(
    library_dir: &Path,
    topic_id: &str,
    entity: Reference,
    token: WriteToken,
) -> Result<Topic, TopicsError> {
    validate_lookup(topic_id)?;
    let path = crate::library::topic_path(library_dir, topic_id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    if fm.entities.iter().any(|i| i.id() == entity.id()) {
        return read_topic(library_dir, topic_id).await;
    }
    require_writable_member(library_dir, &entity).await?;
    // When `summary` is absent, the body supplies the description.
    let description = fm.summary.unwrap_or(body);
    let mut entities = fm.entities;
    entities.push(entity);
    save_topic_from_snapshot(
        library_dir,
        topic_id,
        &fm.title,
        &description,
        fm.threshold,
        entities,
        Some(raw),
        token,
    )
    .await
}

/// Swaps a member's id in place — same list position, same member type. Used when an
/// annotation is replaced under a new id (a color change is delete/create); position is
/// preserved because membership is ordered. No-op if `old_id` is not a member.
pub(crate) async fn replace_topic_entity(
    library_dir: &Path,
    topic_id: &str,
    old_id: &str,
    new_entity: Reference,
    token: WriteToken,
) -> Result<Topic, TopicsError> {
    validate_lookup(topic_id)?;
    let path = crate::library::topic_path(library_dir, topic_id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    let Some(pos) = fm.entities.iter().position(|i| i.id() == old_id) else {
        return read_topic(library_dir, topic_id).await;
    };
    // When `summary` is absent, the body supplies the description.
    let description = fm.summary.unwrap_or(body);
    let mut entities = fm.entities;
    entities[pos] = new_entity;
    save_topic_from_snapshot(
        library_dir,
        topic_id,
        &fm.title,
        &description,
        fm.threshold,
        entities,
        Some(raw),
        token,
    )
    .await
}

/// Removes the member reference with the given ID from the topic.
pub(crate) async fn remove_topic_entity(
    library_dir: &Path,
    topic_id: &str,
    entity_id: &str,
    token: WriteToken,
) -> Result<Topic, TopicsError> {
    validate_lookup(topic_id)?;
    let path = crate::library::topic_path(library_dir, topic_id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    let Some(member) = fm.entities.iter().find(|member| member.id() == entity_id) else {
        return read_topic(library_dir, topic_id).await;
    };
    require_writable_member(library_dir, member).await?;
    // When `summary` is absent, the body supplies the description.
    let description = fm.summary.unwrap_or(body);
    let mut entities = fm.entities;
    entities.retain(|i| i.id() != entity_id);
    save_topic_from_snapshot(
        library_dir,
        topic_id,
        &fm.title,
        &description,
        fm.threshold,
        entities,
        Some(raw),
        token,
    )
    .await
}

pub(crate) async fn remove_deleted_article_references(
    library: &Path,
    topic_id: &str,
    article_ids: &std::collections::HashSet<String>,
    annotation_ids: &std::collections::HashSet<String>,
    token: WriteToken,
) -> Result<(), TopicsError> {
    validate_lookup(topic_id)?;
    let path = crate::library::topic_path(library, topic_id);
    let Some(raw) = super::documents::read_snapshot(&path)
        .await
        .map_err(document_error)?
    else {
        return Ok(());
    };
    let (fm, _) = crate::md::parse_indexed(&raw, &path)?;
    let mut members = fm.entities;
    let before = members.len();
    members.retain(|member| match member {
        Reference::Entry { id } => !article_ids.contains(id),
        Reference::Annotation {
            id,
            article_id: parent,
        } => {
            !parent.as_ref().is_some_and(|id| article_ids.contains(id))
                && !annotation_ids.contains(id)
        }
        Reference::Note { .. } => true,
    });
    if members.len() != before {
        let stored = crate::md::serialize_references(&members)?;
        super::documents::upsert_from_snapshot(&path, &[("items", stored)], None, Some(raw), token)
            .await
            .map_err(document_error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::md::parse_frontmatter;

    const ORIGINAL: &str = "---\ntitle: Original\ncreated: '2026-01-01T00:00:00Z'\ntags: [pinned, research]\n# User metadata\ncustom: {keep: true}\n---\n\nUser-authored body\n\n";

    #[tokio::test]
    async fn topic_save_rejects_an_external_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::topic_path(dir.path(), "topic");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, ORIGINAL).unwrap();
        let snapshot = crate::fs::read_md_capped(&path).await.unwrap();
        let external = ORIGINAL.replace("title: Original", "title: External");
        std::fs::write(&path, &external).unwrap();

        let result = save_topic_from_snapshot(
            dir.path(),
            "topic",
            "Attempted title",
            "",
            None,
            vec![],
            Some(snapshot),
            WriteToken::for_test(),
        )
        .await;

        assert!(matches!(result, Err(TopicsError::ExternalEdit)));
        assert_eq!(
            read_topic(dir.path(), "topic").await.unwrap().title,
            "External"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    }

    #[tokio::test]
    async fn editing_topic_with_block_entities_preserves_members() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::topic_path(dir.path(), "topic");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let raw = "---\nid: topic\ntitle: Original\ncreated: '2026-01-01'\nupdated: '2026-01-02'\nthreshold: 0.8\nitems:\n  - type: entry\n    id: article\n  - type: annotation\n    id: highlight\n    reference: article\n---\n";
        for raw in [
            raw.to_string(),
            raw.replace("  - type:", "- type:")
                .replace("    id:", "  id:")
                .replace("    reference:", "  reference:"),
        ] {
            std::fs::write(&path, &raw).unwrap();
            let fm = parse_frontmatter(&raw).unwrap();
            let expected_entities = serde_json::to_value(&fm.entities).unwrap();
            save_topic(
                dir.path(),
                "topic",
                "Updated",
                "",
                fm.threshold,
                fm.entities,
                WriteToken::for_test(),
            )
            .await
            .unwrap();
            let saved = read_topic(dir.path(), "topic").await.unwrap();
            assert_eq!(saved.title, "Updated");
            assert_eq!(saved.members.len(), 2);
            let stored = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                serde_json::to_value(parse_frontmatter(&stored).unwrap().entities).unwrap(),
                expected_entities
            );
        }
    }

    #[tokio::test]
    async fn topic_updates_preserve_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::topic_path(dir.path(), "topic");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, ORIGINAL).unwrap();
        save_topic(
            dir.path(),
            "topic",
            "Changed",
            "Description",
            None,
            vec![],
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            parse_frontmatter(&saved).unwrap().tags,
            vec!["pinned", "research"]
        );

        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            crate::md::test_frontmatter_values(&saved)["custom"],
            crate::md::test_frontmatter_values(ORIGINAL)["custom"]
        );
        assert!(saved.ends_with("---\n\nUser-authored body\n\n"));
        let fm = parse_frontmatter(&saved).unwrap();
        assert_eq!(fm.tags, vec!["pinned", "research"]);
        assert_eq!(fm.created_at, "2026-01-01T00:00:00Z");
        assert_eq!(fm.summary.as_deref(), Some("Description"));
    }

    #[tokio::test]
    async fn malformed_topic_refuses_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::topic_path(dir.path(), "topic");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let malformed = ORIGINAL.replace("tags: [pinned, research]", "tags: {invalid: true}");
        std::fs::write(&path, &malformed).unwrap();
        let result = save_topic(
            dir.path(),
            "topic",
            "Changed",
            "",
            None,
            vec![],
            WriteToken::for_test(),
        )
        .await;
        assert!(matches!(result, Err(TopicsError::Malformed(_))));
        assert_eq!(std::fs::read_to_string(path).unwrap(), malformed);
    }
}

pub(crate) fn document_error(error: super::entries::EntryError) -> TopicsError {
    use super::entries::EntryError;
    match error {
        EntryError::Io(e) => TopicsError::Io(e),
        EntryError::Malformed(e) => TopicsError::Malformed(e),
        EntryError::TooLarge { max_bytes } => TopicsError::TooLarge { max_bytes },
        EntryError::NotFound => TopicsError::NotFound,
        EntryError::ExternalEdit => TopicsError::ExternalEdit,
        other => TopicsError::Io(std::io::Error::other(other)),
    }
}
