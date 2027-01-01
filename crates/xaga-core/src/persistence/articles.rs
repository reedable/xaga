use std::path::Path;

use crate::{
    domain::non_empty,
    html_text::escape_html,
    library_writer::WriteToken,
    md::Frontmatter,
    md::{FrontmatterAnnotation, Markdown, md_to_article, parse_document},
    persistence::entries::{EntryError, find_entry_path},
    types::{Annotation, Article},
    util::{normalize_url, url_hash12},
};

/// Set or clear a whole-article comment within the serialized Entry lane.
pub(crate) async fn set_article_comment(
    library_dir: &Path,
    id: &str,
    comment: Option<String>,
    token: WriteToken,
) -> Result<Article, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let snapshot = crate::fs::read_md_capped(&path).await?;
    let rendered = super::documents::upsert_from_snapshot(
        &path,
        &[("comment", serde_json::json!(non_empty(comment)))],
        None,
        Some(snapshot),
        token,
    )
    .await?;
    let (fm, body) = crate::md::parse_indexed(&rendered, &path)?;
    project_favorite(library_dir, article_from_document(id, fm, body)).await
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Writes full content to the item's file wherever it lives, preserving `created_at`
/// and any existing annotations. Does not change the item's read state.
/// Returns the saved Article.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn save_article(
    library_dir: &Path,
    id: &str,
    url: &str,
    title: &str,
    published_at: Option<&str>,
    updated_at: Option<&str>,
    summary: Option<&str>,
    favicon: Option<&str>,
    markdown: &str,
    url_data: &std::collections::HashMap<String, String>,
    token: WriteToken,
) -> Result<Article, EntryError> {
    if !crate::persistence::entries::is_safe_id(id) {
        return Err(EntryError::InvalidId);
    }
    let normalized = normalize_url(url)?;
    super::entries::require_active_destination(library_dir, id).await?;

    let (path, file_exists) = match find_entry_path(library_dir, id).await? {
        Some(p) => (p, true),
        None => {
            if !crate::util::is_web_url(&normalized) {
                return Err(EntryError::UnsupportedScheme);
            }
            // No existing file (e.g. bookmark with no synced entry) — create in entries/.
            let entries_path = crate::library::entry_path(library_dir, id);
            crate::fs::create_dir_all_async(entries_path.parent().unwrap()).await?;
            (entries_path, false)
        }
    };

    // Fail closed before writing images or replacing any existing document.
    let existing = if file_exists {
        let raw = crate::fs::read_md_capped(&path).await?;
        let (fm, _) = crate::md::parse_indexed(&raw, &path)?;
        Some((raw, fm))
    } else {
        None
    };
    let existing_favicon = existing.as_ref().and_then(|(_, fm)| fm.favicon.clone());

    // Prepare candidate local URLs, write image files before Markdown, and
    // commit only URLs whose files were successfully persisted.
    let extraction = crate::persistence::images::extract_images(id, markdown, url_data);

    // A successful remote acquisition atomically refreshes the shared URL-identity resource.
    // Failure retains the article's existing local favicon and never removes cached bytes.
    let favicon = match favicon {
        Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
            let shared = crate::util::normalize_url(url)
                .ok()
                .map(|normalized| crate::util::url_hash12(&normalized));
            match crate::persistence::images::extract_shared_favicon(url, url_data) {
                Some((hash, bytes)) => {
                    match crate::persistence::images::write_shared_favicon(
                        library_dir,
                        &hash,
                        bytes,
                        token,
                    )
                    .await
                    {
                        Ok(()) => Some(crate::library::favicon_ref(&hash)),
                        Err(error) => {
                            log::warn!("failed to write shared favicon: {error}");
                            if crate::fs::is_file(crate::library::favicon_path(library_dir, &hash))
                            {
                                Some(crate::library::favicon_ref(&hash))
                            } else {
                                existing_favicon
                            }
                        }
                    }
                }
                None => match shared {
                    Some(hash)
                        if crate::fs::is_file(crate::library::favicon_path(library_dir, &hash)) =>
                    {
                        Some(crate::library::favicon_ref(&hash))
                    }
                    _ => existing_favicon,
                },
            }
        }
        Some(local) => Some(local.to_string()),
        None => existing_favicon,
    };

    let landed =
        crate::persistence::images::write_entry_images(library_dir, id, &extraction.images, token)
            .await;

    let body = extraction.persisted_body(&landed);
    let body = if file_exists {
        crate::persistence::images::reuse_entry_image_refs(library_dir, id, body).await
    } else {
        body
    };
    let mut updates = vec![
        ("source", serde_json::json!(normalized)),
        ("title", serde_json::json!(escape_html(title))),
    ];
    // Initial metadata is supplied only for a newly discovered article.
    if existing.is_none() {
        updates.push((
            "created",
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        ));
        updates.push(("aliases", serde_json::json!([title])));
        updates.push(("is_unread", serde_json::json!(true)));
    }
    for (key, value) in [
        ("published", published_at),
        ("updated", updated_at),
        ("summary", summary),
        ("favicon", favicon.as_deref()),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            updates.push((key, serde_json::json!(value)));
        }
    }
    let rendered = super::documents::upsert_from_snapshot(
        &path,
        &updates,
        Some(&body),
        existing.map(|(raw, _)| raw),
        token,
    )
    .await?;
    let (fm, body) = parse_document(&rendered)?;
    let article = article_from_document(id, fm, body);

    // Sweep image files no longer referenced by the committed document, including
    // frontmatter (summaries, annotations, custom fields). Keeps files whose
    // hash the document still points at (matched by file stem, since the
    // ref is ext-less and the file is `<hash>.<ext>`), so a previously-fetched
    // image that is still referenced but not re-fetched this save is preserved.
    // Best-effort; never fails the save.
    let keep = crate::persistence::images::referenced_image_hashes(id, &rendered);
    crate::persistence::images::gc_entry_images(library_dir, id, &keep, token).await;

    project_favorite(library_dir, article).await
}

/// Saves a favicon that arrived after its article, and makes the article refer to it.
/// Returns the article if its favicon changed. The file is rewritten even with the same
/// bytes, because its date records the request.
pub(crate) async fn save_favicon(
    library_dir: &Path,
    id: &str,
    url: &str,
    data: String,
    token: WriteToken,
) -> Result<Option<Article>, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let snapshot = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&snapshot, &path)?;
    let url_data = std::collections::HashMap::from([(url.to_owned(), data)]);
    let Some((hash, bytes)) = crate::persistence::images::extract_shared_favicon(url, &url_data)
    else {
        return Ok(None);
    };
    let saved = crate::fs::read_async(crate::library::favicon_path(library_dir, &hash)).await;
    let is_same_image = saved.is_ok_and(|saved| saved == bytes);
    crate::persistence::images::write_shared_favicon(library_dir, &hash, bytes, token).await?;

    let reference = crate::library::favicon_ref(&hash);
    let (fm, body) = if fm.favicon.as_deref() == Some(reference.as_str()) {
        if is_same_image {
            return Ok(None);
        }
        (fm, body)
    } else {
        let rendered = super::documents::upsert_from_snapshot(
            &path,
            &[("favicon", serde_json::json!(reference))],
            None,
            Some(snapshot),
            token,
        )
        .await?;
        crate::md::parse_indexed(&rendered, &path)?
    };
    project_favorite(library_dir, article_from_document(id, fm, body))
        .await
        .map(Some)
}

/// Returns the article for the given URL if it exists, or `None` if not found.
/// The ID is derived from the normalised URL hash, matching `create_article`.
pub async fn find_article_with_writer(
    library_dir: &Path,
    url: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Option<Article>, EntryError> {
    let normalized = normalize_url(url)?;
    let id = url_hash12(&normalized);
    match read_article_with_writer(library_dir, &id, writer).await {
        Ok(article) => Ok(Some(article)),
        Err(EntryError::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Builds an [`Article`] from an already-parsed document (used by recovery, which parses once
/// during its scan and hands the domain object straight to indexing).
pub(crate) fn article_from_document(id: &str, fm: Frontmatter, body: String) -> Article {
    md_to_article(Markdown {
        id: id.to_owned(),
        fm,
        body,
    })
}

/// Returns the article for the given id, searching all entry directories.
pub async fn read_article(library_dir: &Path, id: &str) -> Result<Article, EntryError> {
    read_article_with_writer(library_dir, id, None).await
}

/// Read with optional serialized identity repair; no writer means no storage mutation.
pub async fn read_article_with_writer(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Article, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;

    let raw = super::identity::read_markdown(&path, writer, super::identity::Record::Entry).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    project_favorite(library_dir, article_from_document(id, fm, body)).await
}

/// Read the authoritative copy in Trash without repairing identity or projecting favorites.
pub async fn read_trashed_article(library_dir: &Path, id: &str) -> Result<Article, EntryError> {
    let path = crate::library::trash::find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = super::identity::read_markdown(&path, None, super::identity::Record::Entry).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
    let mut article = article_from_document(id, fm, body);
    crate::tags::CachedResolver::new(library_dir)
        .project_entity_tags(&mut article.meta, &mut article.annotations)
        .await;
    article.meta.is_trashed = true;
    Ok(article)
}

/// Resolve an already saved Article by URL, including its Trash copy.
pub async fn find_saved_article(
    library: &Path,
    url: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Option<Article>, EntryError> {
    let id = url_hash12(&normalize_url(url)?);
    match read_trashed_article(library, &id).await {
        Ok(article) => Ok(Some(article)),
        Err(EntryError::NotFound) => find_article_with_writer(library, url, writer).await,
        Err(error) => Err(error),
    }
}

/// Reads direct annotation assignments from the source file, without requiring a cache.
pub(crate) async fn read_annotation_tags(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
) -> Result<Vec<String>, EntryError> {
    read_annotation_tags_with_writer(library_dir, article_id, annotation_id, None).await
}

pub async fn read_annotation_tags_with_writer(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Vec<String>, EntryError> {
    let (_, _, annotations, index) =
        annotation_tag_target(library_dir, article_id, annotation_id, writer).await?;
    Ok(annotations[index].tags.clone())
}

async fn annotation_tag_target(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<(std::path::PathBuf, String, Vec<Annotation>, usize), EntryError> {
    if !crate::persistence::entries::is_safe_id(article_id)
        || !crate::persistence::entries::is_safe_id(annotation_id)
    {
        return Err(EntryError::InvalidId);
    }
    let path = find_entry_path(library_dir, article_id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = super::identity::read_markdown(&path, writer, super::identity::Record::Entry).await?;
    let (fm, _) = crate::md::parse_indexed(&raw, &path)?;
    let mut matches = fm
        .annotations
        .iter()
        .enumerate()
        .filter(|(_, a)| a.id == annotation_id);
    let index = matches.next().ok_or(EntryError::NotFound)?.0;
    if matches.next().is_some() {
        return Err(EntryError::InvalidId);
    }
    Ok((path, raw, fm.annotations, index))
}

pub(crate) async fn set_annotation_tag(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
    tag_id: &str,
    assigned: bool,
    token: WriteToken,
) -> Result<crate::tags::AnnotationTagChange, crate::library_writer::WriterError> {
    let registry = crate::tags::Tags::read(library_dir).await?;
    let (path, raw, annotations, index) =
        annotation_tag_target(library_dir, article_id, annotation_id, None).await?;
    let mut labels = annotations[index].tags.clone();
    let canonical_id = registry.set_assignment(&mut labels, tag_id, assigned)?;
    let value = (!labels.is_empty()).then(|| serde_json::json!(labels));
    super::documents::patch_annotation_field(&path, index, "tags", value, raw, token).await?;
    Ok(crate::tags::AnnotationTagChange {
        entry_id: article_id.into(),
        annotation_id: annotation_id.into(),
        tag_id: canonical_id,
        assigned,
    })
}

/// Adds or updates an annotation in the article's frontmatter (upsert by id). A same-id
/// update must not change the color: a color change is delete/create (color is part of the
/// annotation's identity) and must go through [`replace_annotation`] — a same-id color write
/// is exactly the pattern whose crash-stranded state no reconcile gate can see.
/// Returns the updated Article.
pub(crate) async fn add_annotation(
    library_dir: &Path,
    article_id: &str,
    mut annotation: Annotation,
    _token: WriteToken,
) -> Result<Article, EntryError> {
    annotation.comment = non_empty(annotation.comment);
    let path = find_entry_path(library_dir, article_id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;

    let mut annotations = fm.annotations.clone();
    if let Some(pos) = annotations.iter().position(|a| a.id == annotation.id) {
        if annotations[pos].color != annotation.color {
            return Err(EntryError::ColorChangeRequiresReplace);
        }
        let created_at = annotations[pos].created_at.clone();
        let tags = annotations[pos].tags.clone();
        annotations[pos] = Annotation {
            created_at,
            tags,
            ..annotation
        };
    } else {
        annotations.push(Annotation {
            created_at: chrono::Utc::now().to_rfc3339(),
            ..annotation
        });
    }

    let favicon = fm.favicon.clone();
    let article = article_from_fm(article_id, fm, annotations, favicon, body);
    super::documents::upsert_from_snapshot(
        &path,
        &[(
            "annotations",
            serde_json::json!(
                article
                    .annotations
                    .iter()
                    .map(FrontmatterAnnotation::from)
                    .collect::<Vec<_>>()
            ),
        )],
        None,
        Some(raw),
        _token,
    )
    .await?;
    project_favorite(library_dir, article).await
}

/// Replaces an annotation under a new id — the delete and the create land in one atomic
/// frontmatter write, so no crash point exists where the annotation is deleted but not yet
/// re-created. A color change is modeled as delete/create (color is part of the annotation's
/// identity): the id-set change is what makes a crash-stranded color change visible to the
/// membership diffs in recovery and `reconcile_entry`, which a same-id update would slip past.
/// `created_at` carries over from the old annotation — the highlight is the same selection.
/// Returns the updated [`Article`].
pub(crate) async fn replace_annotation(
    library_dir: &Path,
    article_id: &str,
    old_id: &str,
    mut annotation: Annotation,
    preserve_comment: bool,
    _token: WriteToken,
) -> Result<Article, EntryError> {
    annotation.comment = non_empty(annotation.comment);
    let path = find_entry_path(library_dir, article_id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;

    let mut annotations = fm.annotations.clone();
    if let Some(pos) = annotations.iter().position(|a| a.id == old_id) {
        let created_at = annotations[pos].created_at.clone();
        let tags = annotations[pos].tags.clone();
        annotations[pos] = Annotation {
            created_at,
            tags,
            comment: if preserve_comment {
                annotations[pos].comment.clone()
            } else {
                annotation.comment
            },
            ..annotation
        };
    } else if preserve_comment {
        return Err(EntryError::AnnotationNotFound);
    } else {
        annotations.push(Annotation {
            created_at: chrono::Utc::now().to_rfc3339(),
            ..annotation
        });
    }

    let favicon = fm.favicon.clone();
    let article = article_from_fm(article_id, fm, annotations, favicon, body);
    super::documents::upsert_from_snapshot(
        &path,
        &[(
            "annotations",
            serde_json::json!(
                article
                    .annotations
                    .iter()
                    .map(FrontmatterAnnotation::from)
                    .collect::<Vec<_>>()
            ),
        )],
        None,
        Some(raw),
        _token,
    )
    .await?;
    project_favorite(library_dir, article).await
}

pub(crate) async fn set_annotation_comment(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
    comment: Option<String>,
    token: WriteToken,
) -> Result<Article, EntryError> {
    let path = find_entry_path(library_dir, article_id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let (mut fm, body) = crate::md::parse_indexed(&raw, &path)?;
    let index = fm
        .annotations
        .iter()
        .position(|annotation| annotation.id == annotation_id)
        .ok_or(EntryError::AnnotationNotFound)?;
    let comment = non_empty(comment);
    let value = comment.as_ref().map(|comment| serde_json::json!(comment));
    super::documents::patch_annotation_field(&path, index, "comment", value, raw, token).await?;
    fm.annotations[index].comment = comment;
    project_favorite(library_dir, article_from_document(article_id, fm, body)).await
}

/// Deletes an annotation by id. Returns the updated [`Article`].
pub(crate) async fn delete_annotation(
    library_dir: &Path,
    article_id: &str,
    annotation_id: &str,
    _token: WriteToken,
) -> Result<Article, EntryError> {
    let path = find_entry_path(library_dir, article_id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let (fm, body) = crate::md::parse_indexed(&raw, &path)?;

    let annotations: Vec<Annotation> = fm
        .annotations
        .iter()
        .filter(|a| a.id != annotation_id)
        .cloned()
        .collect();

    let favicon = fm.favicon.clone();
    let article = article_from_fm(article_id, fm, annotations, favicon, body);
    super::documents::upsert_from_snapshot(
        &path,
        &[(
            "annotations",
            serde_json::json!(
                article
                    .annotations
                    .iter()
                    .map(FrontmatterAnnotation::from)
                    .collect::<Vec<_>>()
            ),
        )],
        None,
        Some(raw),
        _token,
    )
    .await?;
    project_favorite(library_dir, article).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn annotation(id: &str, color: &str, comment: &str) -> Annotation {
        Annotation {
            tag_ids: Default::default(),
            tags: vec![],
            id: id.to_string(),
            title: "highlighted text".to_string(),
            reference: String::new(),
            text: vec!["highlighted text".to_string()],
            occurrence: vec![0],
            color: color.to_string(),
            comment: non_empty(Some(comment.to_string())),
            created_at: String::new(),
        }
    }

    const USER_DOCUMENT: &str = r#"---
source: https://example.com/a
title: Original
created: '2026-01-01T00:00:00Z'
published: '2026-01-02T00:00:00Z'
updated: '2026-01-03T00:00:00Z'
summary: |
  First line
  Second line
# User-maintained metadata
aliases: [Original, My alias]
is_unread: true
tags: [research, 'project/custom']
color: blue
custom:
  nested: [one, two]
annotations:
  - id: existing
    text: [highlighted text]
    occurrence: [0]
    color: yellow
    comment: My irreplaceable comment
    created_at: '2026-01-04T00:00:00Z'
favicon: ../images/abcdef123456/112233445566
---

Original body


"#;

    #[test]
    fn article_construction_preserves_document_fields_and_caller_overrides() {
        for (saved_id, expected_id) in [(None, "fallback"), (Some("saved"), "saved")] {
            let (mut fm, body) = parse_document(USER_DOCUMENT).unwrap();
            fm.id = saved_id.map(str::to_owned);
            let expected_favicon = fm.favicon.clone();
            let article = article_from_document("fallback", fm, body.clone());
            assert_eq!(article.meta.id, expected_id);
            assert_eq!(article.meta.title, "Original");
            assert_eq!(article.content, body);
            assert_eq!(article.favicon, expected_favicon);
            assert_eq!(article.annotations[0].id, "existing");
            assert_eq!(article.annotations[0].reference, expected_id);

            let (mut fm, _) = parse_document(USER_DOCUMENT).unwrap();
            fm.id = saved_id.map(str::to_owned);
            let updated = article_from_fm(
                "fallback",
                fm,
                vec![
                    annotation("second", "yellow", ""),
                    annotation("first", "blue", ""),
                ],
                Some("caller-favicon".into()),
                body,
            );
            assert_eq!(
                serde_json::to_value(&updated.meta).unwrap(),
                serde_json::to_value(&article.meta).unwrap()
            );
            assert_eq!(updated.content, article.content);
            assert_eq!(updated.favicon.as_deref(), Some("caller-favicon"));
            assert_eq!(
                updated
                    .annotations
                    .iter()
                    .map(|note| (note.id.as_str(), note.reference.as_str()))
                    .collect::<Vec<_>>(),
                vec![("second", expected_id), ("first", expected_id)]
            );
        }
    }

    fn user_document(lib: &Path) -> std::path::PathBuf {
        let path = crate::library::entry_path(lib, "abcdef123456");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, USER_DOCUMENT).unwrap();
        path
    }

    #[tokio::test]
    async fn refresh_preserves_user_frontmatter_and_absent_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = user_document(dir.path());
        let article = save_article(
            dir.path(),
            "abcdef123456",
            "https://example.com/a",
            "Refreshed",
            None,
            None,
            None,
            None,
            "New body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let stored = std::fs::read_to_string(path).unwrap();
        let stored_fields = crate::md::test_frontmatter_values(&stored);
        let original_fields = crate::md::test_frontmatter_values(USER_DOCUMENT);
        for key in ["aliases", "tags", "is_unread", "custom", "annotations"] {
            assert_eq!(stored_fields[key], original_fields[key], "changed {key}");
        }
        assert_eq!(
            article.meta.summary.as_deref(),
            Some("First line\nSecond line\n")
        );
        assert_eq!(
            article.meta.published_at.as_deref(),
            Some("2026-01-02T00:00:00Z")
        );
        assert_eq!(
            article.meta.updated_at.as_deref(),
            Some("2026-01-03T00:00:00Z")
        );
        assert!(article.meta.is_unread);
        assert!(article.meta.color.is_some());
        assert_eq!(
            article.annotations[0].comment.as_deref(),
            Some("My irreplaceable comment")
        );
        assert_eq!(
            article.favicon.as_deref(),
            Some("../images/abcdef123456/112233445566")
        );
        assert_eq!(article.content, "New body");
    }

    #[tokio::test]
    async fn an_article_that_is_not_a_web_page_is_updated_but_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let images = no_data();
        let save = || {
            save_article(
                dir.path(),
                "abcdef123456",
                "data:text/html,hello",
                "Title",
                None,
                None,
                None,
                None,
                "New body",
                &images,
                WriteToken::for_test(),
            )
        };
        assert!(matches!(save().await, Err(EntryError::UnsupportedScheme)));
        assert!(!crate::library::entry_path(dir.path(), "abcdef123456").exists());

        user_document(dir.path());
        assert_eq!(save().await.unwrap().content, "New body");
    }

    #[tokio::test]
    async fn malformed_frontmatter_refuses_refresh_without_changing_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = user_document(dir.path());
        let malformed = USER_DOCUMENT.replace("occurrence: [0]", "occurrence: not-a-list");
        std::fs::write(&path, &malformed).unwrap();
        let result = save_article(
            dir.path(),
            "abcdef123456",
            "https://example.com/a",
            "Refreshed",
            None,
            None,
            None,
            None,
            "Replacement",
            &no_data(),
            WriteToken::for_test(),
        )
        .await;
        assert!(matches!(result, Err(EntryError::Malformed(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), malformed);
        assert!(!crate::library::entry_images_dir(dir.path(), "abcdef123456").exists());
    }

    #[tokio::test]
    async fn annotation_and_tag_edits_preserve_unrelated_frontmatter_and_body() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let path = user_document(lib);
        add_annotation(
            lib,
            id,
            annotation("new", "yellow", "New note"),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        replace_annotation(
            lib,
            id,
            "new",
            annotation("replacement", "blue", "Recolored"),
            false,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        delete_annotation(lib, id, "replacement", WriteToken::for_test())
            .await
            .unwrap();
        let tags = vec![
            "bookmark".into(),
            "research".into(),
            "project/custom".into(),
        ];
        crate::persistence::entries::set_entry_tags(lib, id, tags.clone(), WriteToken::for_test())
            .await
            .unwrap();
        let stored = std::fs::read_to_string(path).unwrap();
        for key in ["aliases", "custom"] {
            assert_eq!(
                crate::md::test_frontmatter_values(&stored)[key],
                crate::md::test_frontmatter_values(USER_DOCUMENT)[key]
            );
        }
        assert!(stored.ends_with("---\n\nOriginal body\n\n\n"));
        let (fm, _) = parse_document(&stored).unwrap();
        assert_eq!(fm.tags, tags);
        assert_eq!(fm.annotations.len(), 1);
        assert_eq!(
            fm.annotations[0].comment.as_deref(),
            Some("My irreplaceable comment")
        );
        assert_eq!(fm.summary.as_deref(), Some("First line\nSecond line\n"));
    }

    #[tokio::test]
    async fn refresh_keeps_images_referenced_only_from_frontmatter() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let image_url = "https://example.com/comic.png";
        let first = save_article(
            lib,
            id,
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            &format!("![comic]({image_url})"),
            &data(image_url, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let hash = crate::persistence::images::image_url_hash(image_url);
        save_article(
            lib,
            id,
            "https://example.com/a",
            "Title",
            None,
            None,
            Some(&first.content),
            None,
            "Text-only replacement body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert!(crate::library::entry_image_path(lib, id, &format!("{hash}.png")).exists());
    }

    const PNG_DATA: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

    #[tokio::test]
    async fn refresh_without_new_image_bytes_reuses_existing_image() {
        let dir = tempfile::tempdir().unwrap();
        let id = "abcdef123456";
        let image_url = "https://example.com/image.png";
        for bytes in [data(image_url, PNG_DATA), no_data()] {
            let article = save_article(
                dir.path(),
                id,
                "https://example.com/article",
                "Article",
                None,
                None,
                None,
                None,
                &format!("![illustration]({image_url})"),
                &bytes,
                WriteToken::for_test(),
            )
            .await
            .unwrap();
            assert!(article.content.contains("../images/abcdef123456/"));
            assert!(
                crate::persistence::images::read_entry_image_url(dir.path(), id, image_url)
                    .await
                    .is_some()
            );
        }
    }

    fn no_data() -> std::collections::HashMap<String, String> {
        std::collections::HashMap::new()
    }

    fn data(url: &str, data_uri: &str) -> std::collections::HashMap<String, String> {
        std::iter::once((url.to_string(), data_uri.to_string())).collect()
    }

    #[tokio::test]
    async fn save_article_stores_images_and_body_is_local_refs() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let url = "https://example.com/p.png";
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            &format!("intro ![a cat]({url}) outro"),
            &data(url, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = read_article(lib, "abcdef123456").await.unwrap();
        let hash = crate::persistence::images::image_url_hash(url);
        // Body is a local ref; no remote URL and no base64 survive.
        assert!(
            article
                .content
                .contains(&format!("../images/abcdef123456/{hash}"))
        );
        assert!(!article.content.contains("http"));
        assert!(!article.content.contains("base64"));
        // The file was written.
        let images_dir = crate::library::entry_images_dir(lib, "abcdef123456");
        assert_eq!(std::fs::read_dir(&images_dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn legacy_image_map_is_ignored_on_read_and_removed_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let id = "abcdef123456";
        let path = crate::library::entry_path(dir.path(), id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Even an obsolete map with an unexpected shape is unused metadata.
        let raw = "---\nsource: https://example.com/article\ntitle: Legacy\ncreated_at: 2026-01-01T00:00:00Z\nimages: obsolete-metadata\n---\n![alt](../images/abcdef123456/123456abcdef)\n";
        std::fs::write(&path, raw).unwrap();
        let article = read_article(dir.path(), id).await.unwrap();
        assert!(
            article
                .content
                .contains("../images/abcdef123456/123456abcdef")
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        save_article(
            dir.path(),
            id,
            &article.meta.url,
            "Updated",
            None,
            None,
            None,
            None,
            &article.content,
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let stored = std::fs::read_to_string(&path).unwrap();
        assert!(!crate::md::test_frontmatter_values(&stored).contains_key("images"));
        assert!(!stored.contains("obsolete-metadata"));
        assert!(stored.contains("![alt](../images/abcdef123456/123456abcdef)"));
        // Metadata-only saves also omit the unsupported field.
        std::fs::write(&path, raw).unwrap();
        crate::persistence::entries::set_entry_color(
            dir.path(),
            id,
            Some("blue".into()),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let stored = std::fs::read_to_string(&path).unwrap();
        assert!(!crate::md::test_frontmatter_values(&stored).contains_key("images"));
        assert!(
            read_article(dir.path(), id)
                .await
                .unwrap()
                .meta
                .color
                .is_some()
        );
    }

    #[tokio::test]
    async fn resave_local_body_and_favicon_keeps_files_without_frontmatter_map() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let image_url = "https://example.com/image.png";
        let icon_url = "https://example.com/icon.png";
        let mut bytes = data(image_url, PNG_DATA);
        bytes.extend(data(icon_url, PNG_DATA));
        let article = save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(icon_url),
            &format!("![alt]({image_url})"),
            &bytes,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let image_dir = crate::library::entry_images_dir(lib, id);
        let orphan = image_dir.join("000000000000.png");
        std::fs::write(&orphan, b"orphan").unwrap();
        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            article.favicon.as_deref(),
            &article.content,
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert!(
            image_dir
                .join(format!(
                    "{}.png",
                    crate::persistence::images::image_url_hash(image_url)
                ))
                .exists()
        );
        let favicon_hash = crate::util::url_hash12(&crate::util::normalize_url(icon_url).unwrap());
        assert!(crate::library::favicon_path(lib, &favicon_hash).exists());
        assert!(!orphan.exists());
        let stored = std::fs::read_to_string(crate::library::entry_path(lib, id)).unwrap();
        assert!(!stored.contains("images:"));
    }

    #[tokio::test]
    async fn save_article_gcs_images_no_longer_referenced() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let url_a = "https://example.com/a.png";
        let url_b = "https://example.com/b.svg";
        let svg = "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=";

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            &format!("![a]({url_a})"),
            &data(url_a, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let images_dir = crate::library::entry_images_dir(lib, id);
        assert_eq!(std::fs::read_dir(&images_dir).unwrap().count(), 1);

        // Re-save referencing a different image: the first file is swept.
        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            &format!("![b]({url_b})"),
            &data(url_b, svg),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let files: Vec<_> = std::fs::read_dir(&images_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with(".svg"));
    }

    #[tokio::test]
    async fn save_article_keeps_remote_url_when_bytes_absent() {
        // No captured bytes: retain the remote URL without creating a local path.
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let url = "https://example.com/missing.png";
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            &format!("![x]({url})"),
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(lib, "abcdef123456").await.unwrap();
        assert_eq!(article.content, format!("![x]({url})"));
        // No file was written.
        let images_dir = crate::library::entry_images_dir(lib, "abcdef123456");
        assert!(
            std::fs::read_dir(&images_dir)
                .map(|d| d.count())
                .unwrap_or(0)
                == 0
        );
    }

    #[tokio::test]
    async fn partial_image_write_failure_preserves_remote_url_and_successful_local_image() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let good = "https://example.com/good.png";
        let bad = "https://example.com/bad.png";
        let good_hash = crate::persistence::images::image_url_hash(good);
        let bad_hash = crate::persistence::images::image_url_hash(bad);
        // A directory at the destination makes atomic file replacement fail.
        std::fs::create_dir_all(crate::library::entry_image_path(
            lib,
            id,
            &format!("{bad_hash}.png"),
        ))
        .unwrap();
        let mut bytes = data(good, PNG_DATA);
        bytes.extend(data(bad, PNG_DATA));
        let body = format!("![bad]({bad}) ![good]({good}) ![again]({bad})");
        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            &body,
            &bytes,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let saved = read_article(lib, id).await.unwrap();
        assert_eq!(
            saved.content,
            format!("![bad]({bad}) ![good](../images/{id}/{good_hash}) ![again]({bad})")
        );
        assert!(crate::library::entry_image_path(lib, id, &format!("{good_hash}.png")).is_file());
    }

    #[tokio::test]
    async fn save_article_leaves_an_image_free_body_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let body = "# Heading\n\nProse with a [link](https://x.test/) only.\n";
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            body,
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let article = read_article(lib, "abcdef123456").await.unwrap();
        assert_eq!(article.content, body.trim_end());
        assert!(!crate::library::entry_images_dir(lib, "abcdef123456").exists());
    }

    #[tokio::test]
    async fn save_article_stores_the_favicon_and_frontmatter_holds_a_local_ref() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let favicon_url = "https://example.com/favicon.ico";

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(favicon_url),
            "body",
            &data(favicon_url, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = read_article(lib, id).await.unwrap();
        let hash = crate::util::url_hash12(&crate::util::normalize_url(favicon_url).unwrap());

        // Stored value is a local ref — nothing for the main window to fetch.
        assert_eq!(
            article.favicon.as_deref(),
            Some(crate::library::favicon_ref(&hash).as_str())
        );
        assert!(crate::library::favicon_path(lib, &hash).exists());
        assert!(!crate::library::entry_images_dir(lib, id).exists());
    }

    #[tokio::test]
    async fn new_article_has_no_favicon_when_acquisition_fails() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let favicon_url = "https://example.com/favicon.ico";

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(favicon_url),
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = read_article(lib, id).await.unwrap();
        assert!(article.favicon.is_none());
    }

    #[tokio::test]
    async fn failed_acquisition_reuses_the_shared_url_identity_when_cached() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let favicon_url = "https://example.com/favicon.ico";

        save_article(
            lib,
            "first-entry1",
            "https://example.com/a",
            "A",
            None,
            None,
            None,
            Some(favicon_url),
            "body",
            &data(favicon_url, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let first = read_article(lib, "first-entry1").await.unwrap();

        save_article(
            lib,
            "second-entry",
            "https://example.com/b",
            "B",
            None,
            None,
            None,
            Some(favicon_url),
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let second = read_article(lib, "second-entry").await.unwrap();

        assert_eq!(second.favicon, first.favicon);
    }

    #[tokio::test]
    async fn a_later_favicon_updates_only_what_changed() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let url = "https://example.com/favicon.ico";
        let file = crate::library::favicon_path(lib, &url_hash12(&normalize_url(url).unwrap()));
        let save = |data: &str| save_favicon(lib, id, url, data.into(), WriteToken::for_test());
        assert!(matches!(save(PNG_DATA).await, Err(EntryError::NotFound)));
        assert!(!file.exists());

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            None,
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let first = save(PNG_DATA).await.unwrap().unwrap();
        assert_eq!(first.content, "body");
        let saved = read_article(lib, id).await.unwrap();
        assert_eq!(saved.favicon, first.favicon);
        assert!(crate::library::parse_favicon_ref(&saved.favicon.unwrap()).is_some());

        // The same image changes nothing but the date of its file.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(31 * 24 * 60 * 60);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(save(PNG_DATA).await.unwrap().is_none());
        assert!(std::fs::metadata(&file).unwrap().modified().unwrap() > old);

        let replaced = save("data:image/gif;base64,R0lGODlh").await.unwrap();
        assert_eq!(replaced.unwrap().favicon, first.favicon);
        assert_eq!(std::fs::read(&file).unwrap(), b"GIF89a");
    }

    #[tokio::test]
    async fn save_article_does_not_re_hash_an_already_local_favicon() {
        // The re-save path: a second save is fed the ref it wrote last time.
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let favicon_url = "https://example.com/favicon.ico";

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(favicon_url),
            "body",
            &data(favicon_url, PNG_DATA),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let first = read_article(lib, id).await.unwrap().favicon.unwrap();

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(&first),
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = read_article(lib, id).await.unwrap();
        assert_eq!(article.favicon.as_deref(), Some(first.as_str()));
    }

    #[tokio::test]
    async fn entry_image_gc_does_not_remove_the_shared_favicon() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let id = "abcdef123456";
        let favicon_url = "https://example.com/favicon.ico";
        let body_url = "https://example.com/p.png";
        let mut url_data = data(favicon_url, PNG_DATA);
        url_data.insert(body_url.to_string(), PNG_DATA.to_string());

        save_article(
            lib,
            id,
            "https://example.com/a",
            "T",
            None,
            None,
            None,
            Some(favicon_url),
            &format!("![a]({body_url})"),
            &url_data,
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let hash = crate::util::url_hash12(&crate::util::normalize_url(favicon_url).unwrap());
        assert!(crate::library::favicon_path(lib, &hash).exists());
    }

    #[tokio::test]
    async fn replace_annotation_swaps_id_in_one_write_and_carries_created_at() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = add_annotation(
            lib,
            "abcdef123456",
            annotation("old-id", "yellow", "n"),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let created_at = article.annotations[0].created_at.clone();
        assert!(!created_at.is_empty());

        let article = replace_annotation(
            lib,
            "abcdef123456",
            "old-id",
            annotation("new-id", "red", "n"),
            false,
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        // In-memory result and the re-read file agree: old id gone, new id present with the
        // new color and the original created_at.
        for a in [
            article.annotations.clone(),
            read_article(lib, "abcdef123456").await.unwrap().annotations,
        ] {
            assert_eq!(a.len(), 1);
            assert_eq!(a[0].id, "new-id");
            assert_eq!(a[0].color, "red");
            assert_eq!(a[0].created_at, created_at);
        }
    }

    #[tokio::test]
    async fn add_annotation_rejects_same_id_color_change() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        add_annotation(
            lib,
            "abcdef123456",
            annotation("a1", "yellow", "n"),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        // Same id, different color: refused — that path is replace_annotation's.
        let err = add_annotation(
            lib,
            "abcdef123456",
            annotation("a1", "red", "n"),
            WriteToken::for_test(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, EntryError::ColorChangeRequiresReplace));

        // Same id, same color, new comment: a legitimate edit, accepted.
        let article = add_annotation(
            lib,
            "abcdef123456",
            annotation("a1", "yellow", "edited"),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(article.annotations[0].comment.as_deref(), Some("edited"));
    }

    #[tokio::test]
    async fn replace_annotation_missing_old_id_adds_the_new_annotation() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        save_article(
            lib,
            "abcdef123456",
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            None,
            "body",
            &no_data(),
            WriteToken::for_test(),
        )
        .await
        .unwrap();

        let article = replace_annotation(
            lib,
            "abcdef123456",
            "never-existed",
            annotation("new-id", "red", ""),
            false,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(article.annotations.len(), 1);
        assert_eq!(article.annotations[0].id, "new-id");
        assert!(!article.annotations[0].created_at.is_empty());
    }
}

/// Builds the updated [`Article`] from its parsed frontmatter and the new annotation set, so the
/// annotation edit parses once and the producer hands the domain object straight to the queue.
fn article_from_fm(
    article_id: &str,
    mut fm: Frontmatter,
    annotations: Vec<Annotation>,
    favicon: Option<String>,
    body: String,
) -> Article {
    fm.annotations = annotations;
    fm.favicon = favicon;
    article_from_document(article_id, fm, body)
}

pub(super) async fn project_favorite(
    library_dir: &Path,
    mut article: Article,
) -> Result<Article, EntryError> {
    crate::tags::CachedResolver::new(library_dir)
        .project_entity_tags(&mut article.meta, &mut article.annotations)
        .await;
    article.meta.is_favorite = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::favorites::FavoriteTarget::Entry {
            id: article.meta.id.clone(),
        });
    Ok(article)
}

#[cfg(test)]
mod annotation_tag_tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::library_writer::LibraryWriter;

    const SOURCE: &str = "---\nsource: https://example.org/a\ncustom: '001' # retain\ntags: [Article]\nannotations:\n  - id: note\n    text: [selection]\n    occurrence: [0]\n    color: yellow\n    comment: Original\n    created_at: yesterday\n    custom: retained # annotation metadata\n  - id: sibling\n    text: [other]\n    occurrence: [0]\n    color: blue\n    created_at: yesterday\n---\n\nExact **body**\n\n";

    #[tokio::test]
    async fn reads_registered_tag_ids_without_discovering_labels() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "a");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, SOURCE).unwrap();
        let mut registry = crate::tags::Tags::default();
        registry.discover(&["Work".into()]).unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        registry.write_upgrade(dir.path(), &lock).await.unwrap();

        let article = read_article(dir.path(), "a").await.unwrap();
        assert_eq!(article.meta.tag_ids.as_deref(), Some([].as_slice()));
        assert_eq!(
            tokio::fs::read_to_string(crate::library::tags_path(dir.path()))
                .await
                .unwrap(),
            registry.serialize().unwrap(),
        );

        let source = SOURCE.replace("tags: [Article]", "tags: [Article, Work]");
        std::fs::write(&path, source).unwrap();
        let article = read_article(dir.path(), "a").await.unwrap();
        assert_eq!(
            article.meta.tag_ids.as_deref(),
            Some([registry.tags[0].id.clone()].as_slice())
        );
        let json = serde_json::to_value(&article.meta).unwrap();
        assert_eq!(json["tagIds"][0], registry.tags[0].id);

        std::fs::write(crate::library::tags_path(dir.path()), "[").unwrap();
        let article = read_article(dir.path(), "a").await.unwrap();
        assert_eq!(article.meta.tag_ids, crate::domain::TagValues::Unknown);
        assert!(
            serde_json::to_value(&article.meta)
                .unwrap()
                .get("tagIds")
                .is_none()
        );
    }

    #[tokio::test]
    async fn assignment_preserves_other_bytes_and_latest_tags_through_edits() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(
            crate::library::entry_path(dir.path(), "fixture")
                .parent()
                .unwrap(),
        )
        .unwrap();
        let path = crate::library::entry_path(dir.path(), "a");
        std::fs::write(&path, SOURCE).unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let stale = read_article(dir.path(), "a").await.unwrap().annotations[0].clone();
        writer
            .set_annotation_tag("a".into(), "note".into(), tag.id.clone(), true)
            .await
            .unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("custom: '001' # retain"));
        assert!(saved.contains("custom: retained # annotation metadata"));
        assert!(saved.ends_with("---\n\nExact **body**\n\n"));
        let article = read_article(dir.path(), "a").await.unwrap();
        assert_eq!(article.annotations[0].tags, vec!["Research"]);
        assert!(article.annotations[1].tags.is_empty());
        assert_eq!(article.meta.tags.as_deref().unwrap(), &["Article"]);
        let mut edited = stale;
        edited.comment = Some("Edited".into());
        writer
            .add_annotation(
                crate::library_writer::Tier::Interactive,
                "a".into(),
                edited.clone(),
            )
            .await
            .unwrap();
        assert_eq!(
            read_annotation_tags(dir.path(), "a", "note").await.unwrap(),
            vec!["Research"]
        );
        writer
            .save_article(
                crate::library_writer::Tier::Interactive,
                "a".into(),
                "https://example.org/a".into(),
                "Refreshed".into(),
                None,
                None,
                None,
                None,
                "Refreshed body".into(),
                Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            read_annotation_tags(dir.path(), "a", "note").await.unwrap(),
            vec!["Research"]
        );
        edited.id = "replacement".into();
        edited.color = "red".into();
        writer
            .replace_annotation_with_comment_policy(
                crate::library_writer::Tier::Interactive,
                "a".into(),
                "note".into(),
                edited,
                false,
            )
            .await
            .unwrap();
        assert_eq!(
            read_annotation_tags(dir.path(), "a", "replacement")
                .await
                .unwrap(),
            vec!["Research"]
        );
        writer
            .set_annotation_tag("a".into(), "replacement".into(), tag.id, false)
            .await
            .unwrap();
        assert!(
            read_annotation_tags(dir.path(), "a", "replacement")
                .await
                .unwrap()
                .is_empty()
        );
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("tags: []"));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn missing_invalid_and_unknown_targets_do_not_mutate_source() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(
            crate::library::entry_path(dir.path(), "fixture")
                .parent()
                .unwrap(),
        )
        .unwrap();
        let path = crate::library::entry_path(dir.path(), "a");
        std::fs::write(&path, SOURCE).unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        for (parent, annotation, tag_id) in [
            ("a", "missing", tag.id.as_str()),
            ("../a", "note", tag.id.as_str()),
            ("a", "note", "unknown"),
        ] {
            assert!(
                writer
                    .set_annotation_tag(parent.into(), annotation.into(), tag_id.into(), true)
                    .await
                    .is_err()
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), SOURCE);
        }
        writer.shutdown().await;
    }
}

#[cfg(test)]
mod annotation_tag_index_tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        embeddings::{EmbeddingEntry, EmbeddingsDb},
        library_writer::{LibraryWriter, Tier},
    };

    async fn setup() -> (tempfile::TempDir, LibraryWriter, EmbeddingsDb) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(
            crate::library::entry_path(dir.path(), "fixture")
                .parent()
                .unwrap(),
        )
        .unwrap();
        std::fs::write(crate::library::entry_path(dir.path(), "parent"), "---\nsource: https://example.org/a\nannotations:\n- id: first\n  text: [First]\n  occurrence: [0]\n  color: blue\n  created_at: yesterday\n- id: second\n  text: [Second]\n  occurrence: [0]\n  color: yellow\n  created_at: yesterday\n---\n\nBody\n").unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        (dir, writer, db)
    }

    #[tokio::test]
    async fn concurrent_annotation_and_comment_writes_preserve_independent_assignments() {
        let (dir, writer, _) = setup().await;
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let mut stale = read_article(dir.path(), "parent")
            .await
            .unwrap()
            .annotations[0]
            .clone();
        stale.comment = Some("Comment".into());
        let (first, second, comment) = tokio::join!(
            writer.set_annotation_tag("parent".into(), "first".into(), tag.id.clone(), true),
            writer.set_annotation_tag("parent".into(), "second".into(), tag.id.clone(), true),
            writer.add_annotation(Tier::Interactive, "parent".into(), stale),
        );
        first.unwrap();
        second.unwrap();
        comment.unwrap();
        let article = read_article(dir.path(), "parent").await.unwrap();
        assert!(
            article
                .annotations
                .iter()
                .all(|a| a.tags == vec!["Research"])
        );
        assert_eq!(article.annotations[0].comment.as_deref(), Some("Comment"));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn annotation_only_tag_edits_recover_without_changing_vectors() {
        let (dir, writer, db) = setup().await;
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let article = read_article(dir.path(), "parent").await.unwrap();
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        crate::embeddings::pipeline::reconcile_entry(
            &article,
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
        )
        .await
        .unwrap();
        for id in ["parent", "first", "second"] {
            let mut row = db.find_entry_by_id(id).await.unwrap().unwrap();
            row.vector = Some(vec![0.5; 384]);
            db.upsert(row).await.unwrap();
        }
        writer
            .set_annotation_tag("parent".into(), "first".into(), tag.id.clone(), true)
            .await
            .unwrap();
        struct Sink(Vec<(Article, Vec<String>, crate::tags::AnnotationTagIds)>);
        impl crate::recovery::CorrectionSink for Sink {
            fn topic(&mut self, _: crate::types::Topic) {}
            fn entry(&mut self, _: crate::types::Entry) {}
            fn article(
                &mut self,
                a: Article,
                tags: Vec<String>,
                annotations: crate::tags::AnnotationTagIds,
            ) {
                self.0.push((a, tags, annotations));
            }
        }
        let mut sink = Sink(Vec::new());
        crate::recovery::embeddings::scan_library(dir.path(), &db, &mut sink, Some(&writer))
            .await
            .unwrap();
        assert_eq!(sink.0.len(), 1);
        let (current, tags, ids) = &sink.0[0];
        assert_eq!(ids["first"], vec![tag.id.clone()]);
        crate::embeddings::pipeline::reconcile_entry_with_tag_changes(
            current,
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
            None,
            Some(tags),
            Some(ids),
        )
        .await
        .unwrap();
        let row = db.find_entry_by_id("first").await.unwrap().unwrap();
        assert_eq!(row.tags, vec![tag.id]);
        assert_eq!(row.vector, Some(vec![0.5; 384]));
        assert!(
            db.find_entry_by_id("second")
                .await
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );
        let mut settled = Sink(Vec::new());
        crate::recovery::embeddings::scan_library(dir.path(), &db, &mut settled, Some(&writer))
            .await
            .unwrap();
        assert!(settled.0.is_empty());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn annotation_merge_collapses_both_participants_and_preserves_vectors() {
        let (dir, writer, db) = setup().await;
        let research = writer.create_tag("Research".into()).await.unwrap().tag;
        let work = writer.create_tag("Work".into()).await.unwrap().tag;
        for tag in [&research, &work] {
            writer
                .set_annotation_tag("parent".into(), "first".into(), tag.id.clone(), true)
                .await
                .unwrap();
        }
        writer
            .set_annotation_tag("parent".into(), "second".into(), research.id.clone(), true)
            .await
            .unwrap();
        let article = read_article(dir.path(), "parent").await.unwrap();
        let (_, tags) = writer
            .resolve_annotation_tags("parent".into())
            .await
            .unwrap();
        let mut rows = Vec::new();
        for a in &article.annotations {
            let mut row = crate::embeddings::pipeline::annotation_embedding_entry(
                &article.meta,
                a,
                vec!["topic".into()],
                Some(vec![0.5; 384]),
            );
            row.tags = tags[&a.id].clone();
            rows.push(row);
        }
        db.create_batch(rows).await.unwrap();
        let snapshot =
            crate::tags::merge::begin(&writer, &db, research.id.clone(), work.id.clone(), None)
                .await
                .unwrap();
        let survivor = snapshot.merging[0].survivor_id.clone();
        crate::tags::conversion::resume(&writer, &db).await.unwrap();
        let current = read_article(dir.path(), "parent").await.unwrap();
        assert!(current.annotations.iter().all(|a| a.tags == vec!["Work"]));
        for id in ["first", "second"] {
            let row = db.find_entry_by_id(id).await.unwrap().unwrap();
            assert_eq!(row.tags, vec![survivor.clone()]);
            assert_eq!(row.vector, Some(vec![0.5; 384]));
            assert_eq!(row.topics, vec!["topic"]);
        }
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn pending_parent_cleanup_survives_replacement_and_cache_loss() {
        let (dir, writer, db) = setup().await;
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        for id in ["first", "second"] {
            writer
                .set_annotation_tag("parent".into(), id.into(), tag.id.clone(), true)
                .await
                .unwrap();
        }
        let article = read_article(dir.path(), "parent").await.unwrap();
        let (_, ids) = writer
            .resolve_annotation_tags("parent".into())
            .await
            .unwrap();
        let mut rows = vec![EmbeddingEntry::from_article(
            &article,
            Some(vec![0.5; 384]),
            vec![],
        )];
        for a in &article.annotations {
            let mut row = crate::embeddings::pipeline::annotation_embedding_entry(
                &article.meta,
                a,
                vec![],
                Some(vec![0.5; 384]),
            );
            row.tags = ids[&a.id].clone();
            rows.push(row);
        }
        db.create_batch(rows).await.unwrap();
        assert_eq!(
            db.tag_entry_id_batch(&tag.id, None, 1024).await.unwrap(),
            vec!["parent"]
        );
        writer.delete_tag(tag.id.clone()).await.unwrap();
        writer
            .mutate_tags(crate::tags::Mutation::Checkpoint {
                id: tag.id.clone(),
                revision: 0,
                phase: crate::tags::Phase::Files,
                progress: crate::tags::Progress {
                    pending: vec!["parent".into()],
                    ..Default::default()
                },
            })
            .await
            .unwrap();
        let mut replacement = article.annotations[0].clone();
        replacement.id = "replaced".into();
        replacement.color = "red".into();
        writer
            .replace_annotation_with_comment_policy(
                Tier::Interactive,
                "parent".into(),
                "first".into(),
                replacement,
                false,
            )
            .await
            .unwrap();
        db.delete_by_ids(&["first".into(), "second".into(), "parent".into()])
            .await
            .unwrap();
        crate::tags::conversion::resume(&writer, &db).await.unwrap();
        let current = read_article(dir.path(), "parent").await.unwrap();
        assert_eq!(current.annotations[0].id, "replaced");
        assert!(current.annotations.iter().all(|a| a.tags.is_empty()));
        assert!(
            crate::tags::Tags::read(dir.path())
                .await
                .unwrap()
                .tags
                .is_empty()
        );
        writer.shutdown().await;
    }
}

#[cfg(test)]
mod annotation_tag_layout_tests {
    use super::*;
    use crate::library::LibraryLocation;
    #[tokio::test]
    async fn patches_block_and_flow_annotation_records_without_changing_siblings() {
        let layouts = [
            "annotations:\n- id: note\n  text: [text]\n  occurrence: [0]\n  color: blue\n  created_at: today\n",
            "annotations:\n- tags: [Research]\n  id: note\n  text: [text]\n  occurrence: [0]\n  color: blue\n  created_at: today\n",
            "annotations: [{id: note, text: [text], occurrence: [0], color: blue, created_at: today}]\n",
            "annotations: [{tags: [Research], id: note, text: [text], occurrence: [0], color: blue, created_at: today}]\n",
            "annotations: [{id: note, tags: [Research], text: [text], occurrence: [0], color: blue, created_at: today}]\n",
            "annotations: [{id: note, text: [text], occurrence: [0], color: blue, created_at: today, tags: [Research]}]\n",
        ];
        for layout in layouts.into_iter().chain([
            "annotations:\n- tags: [Research]\n  # retain sibling\n  id: note\n  text: [text]\n  occurrence: [0]\n  color: blue\n  created_at: today\n",
            "annotations:\n- id: note\n  text: [text]\n  occurrence: [0]\n  color: blue\n  created_at: today\n  tags:\n  - Research\n  # retain sibling\ncustom_nested: retained\n",
        ]) {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(crate::library::entry_path(dir.path(), "fixture").parent().unwrap()).unwrap();
            let path = crate::library::entry_path(dir.path(), "parent");
            let original = format!(
                "---\nsource: https://example.org/a\n{layout}custom: '001' # retain\n---\n\nExact body\n"
            );
            std::fs::write(&path, &original).unwrap();
            let writer = crate::library_writer::LibraryWriter::start(
                LibraryLocation::local(dir.path()),
                crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
            );
            let tag = writer.create_tag("Research".into()).await.unwrap().tag;
            writer
                .set_annotation_tag("parent".into(), "note".into(), tag.id.clone(), true)
                .await
                .unwrap_or_else(|e| panic!("{layout}: {e}"));
            assert_eq!(
                read_annotation_tags(dir.path(), "parent", "note")
                    .await
                    .unwrap_or_else(|e| panic!("layout={layout}\nsaved={}\nerror={e}", std::fs::read_to_string(&path).unwrap())),
                vec!["Research"]
            );
            writer
                .set_annotation_tag("parent".into(), "note".into(), tag.id, false)
                .await
                .unwrap_or_else(|e| panic!("{layout}: {e}"));
            let raw = std::fs::read_to_string(path).unwrap();
            assert!(
                read_annotation_tags(dir.path(), "parent", "note")
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(raw.contains("custom: '001' # retain"));
            assert!(raw.ends_with("---\n\nExact body\n"));
            assert!(!raw.contains("tags:"));
            if layout.contains("# retain sibling") { assert!(raw.contains("# retain sibling")); }

            writer.shutdown().await;
        }
    }
}
