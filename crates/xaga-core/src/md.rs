//! Intersection of Markdown and domain
//! File system concerns should be managed by `persistence` layer

use std::sync::LazyLock;

use noyalib::ParserConfig;
use noyalib::policy::DenyAnchors;

use crate::types::{Annotation, Article, Entry, Reference, Topic};

/// The frontmatter parser config. `DenyAnchors` rejects any `&anchor`,
/// `*alias`, or `<<:` merge key at parse time; `strict()` applies noyalib's
/// stricter parse preset on top. Anchors in yaml are not supported.
/// Read docs/architecture/security/handling_persisted_content.md
static FM_PARSER: LazyLock<ParserConfig> =
    LazyLock::new(|| ParserConfig::strict().with_policy(DenyAnchors));

/// A `.md` document that could not be read as frontmatter + body.
#[derive(Debug, thiserror::Error)]
pub enum MdError {
    #[error("missing `---` frontmatter delimiters")]
    Delimiter,
    #[error("invalid frontmatter: {0}")]
    Frontmatter(String),
}

/// Represends the .md storage format
pub(crate) struct Markdown {
    pub id: String,
    pub fm: Frontmatter,
    pub body: String,
}

/// Parses both the header fields and the markdown body from a `---`-delimited document.
pub fn parse_document(raw: &str) -> Result<(Frontmatter, String), MdError> {
    parse_document_with_diagnostic(raw).map_err(|(error, _)| error)
}

/// Presence differs from an explicitly stored null or empty string.
pub(crate) fn has_summary_field(raw: &str) -> Result<bool, MdError> {
    parse_document(raw)?;
    let rest = raw
        .trim_start()
        .strip_prefix("---\n")
        .ok_or(MdError::Delimiter)?;
    let end = rest.find("\n---\n").ok_or(MdError::Delimiter)?;
    let fields: std::collections::BTreeMap<String, noyalib::Value> =
        noyalib::from_str_with_config(&rest[..end], &FM_PARSER)
            .map_err(|e| MdError::Frontmatter(e.to_string()))?;
    Ok(fields.contains_key("summary"))
}

/// Merge supplied fields into parsed frontmatter and serialize the mapping.
/// YAML quoting, indentation and collection layout belong to the serializer.
/// Omitted fields retain their values; an omitted body retains its exact bytes.
pub(crate) fn patch_document(
    raw: &str,
    updates: &[(&str, serde_json::Value)],
    body: Option<&str>,
) -> Result<String, MdError> {
    patch_fields(raw, updates, body, true)
}

pub(crate) fn patch_identity(raw: &str, id: &str) -> Result<String, MdError> {
    patch_fields(raw, &[("id", serde_json::json!(id))], None, false)
}

fn patch_fields(
    raw: &str,
    updates: &[(&str, serde_json::Value)],
    body: Option<&str>,
    cleanup: bool,
) -> Result<String, MdError> {
    parse_document(raw)?;
    let trimmed = raw.trim_start();
    let prefix = &raw[..raw.len() - trimmed.len()];
    let rest = trimmed.strip_prefix("---\n").ok_or(MdError::Delimiter)?;
    let end = rest.find("\n---\n").ok_or(MdError::Delimiter)?;
    let mut fields: std::collections::BTreeMap<String, noyalib::Value> =
        noyalib::from_str_with_config(&quote_numeric_references(&rest[..end]), &FM_PARSER)
            .map_err(|e| MdError::Frontmatter(e.to_string()))?;
    for (key, value) in updates {
        fields.insert(
            (*key).to_owned(),
            noyalib::to_value(value).map_err(|e| MdError::Frontmatter(e.to_string()))?,
        );
    }
    if cleanup && fields.get("is_unread") == Some(&noyalib::Value::Bool(false)) {
        fields.remove("is_unread");
    }
    if cleanup && fields.get("color") == Some(&noyalib::Value::Null) {
        fields.remove("color");
    }
    if updates
        .iter()
        .any(|(key, value)| matches!(*key, "note" | "reference") && value.is_null())
    {
        for (key, value) in updates {
            if matches!(*key, "note" | "reference") && value.is_null() {
                fields.remove(*key);
            }
        }
    }
    // Unsupported image-map storage is omitted on every save (crash_consistency.md).
    if cleanup {
        fields.remove("images");
    }
    // Block scalars in noyalib 0.0.15 do not preserve embedded carriage returns.
    // Let the library escape them in quoted strings instead.
    let config = noyalib::SerializerConfig::new().block_scalars(false);
    let yaml = noyalib::to_string_with_config(&fields, &config)
        .map_err(|e| MdError::Frontmatter(e.to_string()))?;
    let suffix = match body {
        Some(body) => format!("\n{body}\n"),
        None => rest[end + 5..].to_string(),
    };
    let rendered = format!(
        "{prefix}---\n{}\n---\n{suffix}",
        yaml.trim_end_matches('\n')
    );
    parse_document(&rendered)?;
    Ok(rendered)
}

#[cfg(test)]
pub(crate) fn test_frontmatter_values(
    raw: &str,
) -> std::collections::BTreeMap<String, noyalib::Value> {
    let yaml = raw
        .trim_start()
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---\n")
        .unwrap()
        .0;
    noyalib::from_str_with_config(yaml, &FM_PARSER).unwrap()
}

/// Untyped fields for narrowly owned nested patches; validated with the normal parser first.
pub(crate) fn frontmatter_json(raw: &str) -> Result<serde_json::Value, MdError> {
    parse_document(raw)?;
    let yaml = raw
        .trim_start()
        .strip_prefix("---\n")
        .ok_or(MdError::Delimiter)?;
    let end = yaml.find("\n---\n").ok_or(MdError::Delimiter)?;
    let value: std::collections::BTreeMap<String, noyalib::Value> =
        noyalib::from_str_with_config(&yaml[..end], &FM_PARSER)
            .map_err(|e| MdError::Frontmatter(e.to_string()))?;
    serde_json::to_value(value).map_err(|e| MdError::Frontmatter(e.to_string()))
}

/// Converts .md storage format to Topic domain object
pub(crate) fn md_to_topic(md: Markdown) -> Topic {
    let is_favorite = false;

    Topic {
        id: md.fm.id.unwrap_or(md.id),
        title: md.fm.title,
        created_at: md.fm.created_at,
        updated_at: md.fm.updated_at,
        summary: md.fm.summary,
        threshold: md.fm.threshold,
        is_favorite,
        entry_count: 0,
        unread_count: 0,
        saved_count: 0,
        count_pending: false,
        members: md.fm.entities,
    }
}

/// Converts .md storage format to Article domain object
pub(crate) fn md_to_article(mut md: Markdown) -> Article {
    let content = std::mem::take(&mut md.body);
    let favicon = md.fm.favicon.take();
    let note = md.fm.note.clone();
    let (meta, mut annotations) = md_to_entry_with_annotations(md);

    for annotation in &mut annotations {
        annotation.reference.clone_from(&meta.id);
    }

    Article {
        note,
        meta,
        annotations,
        content,
        favicon,
    }
}

/// Converts .md storage format to Entry domain object
pub(crate) fn md_to_entry(md: Markdown) -> Entry {
    let has_comment = md.fm.has_comment();
    let is_unread = md.fm.is_unread.unwrap_or(false);
    let id = md.fm.id.unwrap_or(md.id);
    let resource_reference = md
        .fm
        .resource_reference
        .filter(|reference| {
            crate::library::parse_resource_reference(reference) == Some(id.as_str())
        })
        .map_or(
            crate::domain::ResourceReference::None,
            crate::domain::ResourceReference::Stored,
        );

    Entry {
        resource_reference,
        tag_ids: Default::default(),
        is_trashed: false,
        has_comment: Some(has_comment),
        has_annotations: Some(!md.fm.annotations.is_empty()),
        id,
        url: md.fm.source,
        title: md.fm.title,
        created_at: md.fm.created_at,
        published_at: md.fm.published_at,
        updated_at: md.fm.updated_at,
        summary: md.fm.summary,
        is_unread,
        is_favorite: false,
        color: md.fm.color,
        imported_at: md.fm.imported_at,
        tags: crate::domain::TagValues::Known(md.fm.tags),
    }
}

pub(crate) fn md_to_entry_with_annotations(mut md: Markdown) -> (Entry, Vec<Annotation>) {
    let annotations = std::mem::take(&mut md.fm.annotations);
    let mut entry = md_to_entry(md);
    entry.has_annotations = Some(!annotations.is_empty());
    (entry, annotations)
}

// ── Frontmatter: the `---`-delimited header parsing (the `.md` inbound boundary) ──

/// The parsed header fields of a `.md` document.
pub struct Frontmatter {
    pub resource_reference: Option<String>,
    pub id: Option<String>,
    pub source: String,
    pub title: String,
    pub created_at: String,
    pub published_at: Option<String>,
    pub updated_at: Option<String>,
    pub imported_at: Option<String>,
    pub summary: Option<String>,
    pub note: Option<String>,
    pub annotations: Vec<Annotation>,
    pub threshold: Option<f32>,
    pub tags: Vec<String>,
    pub is_unread: Option<bool>,
    pub color: Option<String>,
    pub favicon: Option<String>,
    pub entities: Vec<Reference>,
}

impl Frontmatter {
    /// Whether the document has a whole-article comment.
    pub(crate) fn has_comment(&self) -> bool {
        self.note.as_deref().is_some_and(|note| !note.is_empty())
    }
}

/// Parses only the header fields from a `---`-delimited document.
#[cfg(test)]
pub(crate) fn parse_frontmatter(raw: &str) -> Result<Frontmatter, MdError> {
    Ok(parse_document(raw)?.0)
}

/// The `.md` frontmatter storage shape for an annotation. Storage keeps `note`; the domain
/// `Annotation`'s `title`/`content` are derived here at the boundary (title = highlighted text,
/// content = note). Mapped to/from the domain type by the `From` impls below.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct FrontmatterAnnotation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reference: String,
    pub text: Vec<String>,
    pub occurrence: Vec<u32>,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub created_at: String,
}

impl From<FrontmatterAnnotation> for Annotation {
    fn from(a: FrontmatterAnnotation) -> Self {
        Annotation {
            tag_ids: Default::default(),
            tags: a.tags,
            title: a.text.join(" "),
            content: a.note.unwrap_or_default(),
            id: a.id,
            reference: a.reference,
            text: a.text,
            occurrence: a.occurrence,
            color: a.color,
            created_at: a.created_at,
        }
    }
}

impl From<&Annotation> for FrontmatterAnnotation {
    fn from(a: &Annotation) -> Self {
        FrontmatterAnnotation {
            tags: a.tags.clone(),
            id: a.id.clone(),
            reference: a.reference.clone(),
            text: a.text.clone(),
            occurrence: a.occurrence.clone(),
            color: a.color.clone(),
            note: (!a.content.is_empty()).then(|| a.content.clone()),
            created_at: a.created_at.clone(),
        }
    }
}

#[derive(serde::Deserialize, Default)]
struct FrontmatterRaw {
    #[serde(default, rename = "reference")]
    resource_reference: Option<noyalib::Value>,
    #[serde(default, deserialize_with = "deserialize_identity")]
    id: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    created: String,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    imported: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    annotations: Vec<FrontmatterAnnotation>,
    #[serde(default)]
    threshold: Option<f32>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    is_unread: Option<bool>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    favicon: Option<String>,
    #[serde(default, rename = "items", deserialize_with = "deserialize_references")]
    entities: Vec<Reference>,
}

// Absence is repairable; a present null, nonstring or empty value is malformed.
fn deserialize_identity<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    use serde::Deserialize;
    let id = String::deserialize(d)?;
    if !crate::persistence::entries::is_safe_id(&id) {
        return Err(serde::de::Error::custom("invalid document identity"));
    }
    Ok(Some(id))
}

pub(crate) fn resolve_identity(
    fm: &Frontmatter,
    path: &std::path::Path,
) -> Result<String, MdError> {
    crate::persistence::identity::resolve(fm.id.as_deref(), path).map_err(MdError::Frontmatter)
}

/// Offline converters accept legacy fields, but use the same local identity rules.
pub(crate) fn validate_identity_yaml(yaml: &str, path: &std::path::Path) -> Result<(), MdError> {
    #[derive(serde::Deserialize)]
    struct Identity {
        #[serde(default, deserialize_with = "deserialize_identity")]
        id: Option<String>,
    }
    let header: Identity = noyalib::from_str_with_config(yaml, &FM_PARSER)
        .map_err(|e| MdError::Frontmatter(e.to_string()))?;
    crate::persistence::identity::resolve(header.id.as_deref(), path)
        .map_err(MdError::Frontmatter)?;
    Ok(())
}

pub(crate) fn parse_indexed(
    raw: &str,
    path: &std::path::Path,
) -> Result<(Frontmatter, String), MdError> {
    let (fm, body) = parse_document(raw)?;
    resolve_identity(&fm, path)?;
    Ok((fm, body))
}

/// Older writers left annotation parent IDs unquoted. A 12-hex-digit ID made only of digits, or of
/// digits around one `e`, is a YAML integer or float, which discards the ID's text. Quote exactly
/// those plain scalars so they read back as the strings that were written.
fn quote_numeric_references(yaml: &str) -> std::borrow::Cow<'_, str> {
    let Ok(document) = noyalib::cst::parse_document(yaml) else {
        return yaml.into();
    };
    let mut edits = Vec::new();
    // Entry members carry no reference, so visit every member rather than stopping at the first gap.
    let mut index = 0;
    while document.span_at(&format!("items[{index}]")).is_some() {
        if let Some(span) = document.span_at(&format!("items[{index}].reference")) {
            let text = yaml[span.0..span.1].trim();
            let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
            let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            if digits(mantissa) && digits(exponent) {
                edits.push((span, serde_json::Value::from(text).to_string()));
            }
        }
        index += 1;
    }
    if edits.is_empty() {
        return yaml.into();
    }
    let mut quoted = yaml.to_owned();
    for ((start, end), replacement) in edits.into_iter().rev() {
        quoted.replace_range(start..end, &replacement);
    }
    quoted.into()
}

// Translate the existing frontmatter encoding into the shared domain Reference.
fn deserialize_references<'de, D>(deserializer: D) -> Result<Vec<Reference>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::{Deserialize, de::Error};

    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    values
        .into_iter()
        .map(|mut value| {
            let fields = value
                .as_object_mut()
                .ok_or_else(|| D::Error::custom("expected a member reference"))?;
            let kind = fields
                .remove("type")
                .ok_or_else(|| D::Error::missing_field("type"))?;
            if !matches!(kind.as_str(), Some("entry" | "annotation")) {
                return Err(D::Error::custom(
                    "topic members must be entries or annotations",
                ));
            }
            let is_annotation = kind.as_str() == Some("annotation");
            fields.insert("__kind".into(), kind);
            fields.remove("articleId");
            if is_annotation && let Some(article_id) = fields.remove("reference") {
                let id = article_id
                    .as_str()
                    .ok_or_else(|| D::Error::custom("annotation reference must be a string"))?;
                if !id.is_empty() {
                    fields.insert("articleId".into(), article_id);
                }
            }
            serde_json::from_value(value).map_err(D::Error::custom)
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn serialize_references(references: &[Reference]) -> Result<serde_json::Value, MdError> {
    references
        .iter()
        .map(|reference| match reference {
            Reference::Entry { id } => Ok(serde_json::json!({ "type": "entry", "id": id })),
            Reference::Annotation { id, article_id } => Ok(serde_json::json!({
                "type": "annotation", "id": id, "reference": article_id.as_deref().unwrap_or("")
            })),
            Reference::Note { .. } => Err(MdError::Frontmatter(
                "topic members must be entries or annotations".into(),
            )),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
}

/// The second error field contains only parser categories and numeric locations.
pub(crate) fn parse_document_with_diagnostic(
    raw: &str,
) -> Result<(Frontmatter, String), (MdError, String)> {
    let delimiter = || (MdError::Delimiter, MdError::Delimiter.to_string());
    let raw = raw.trim_start();
    let rest = raw.strip_prefix("---\n").ok_or_else(delimiter)?;
    let end = rest.find("\n---\n").ok_or_else(delimiter)?;
    let yaml = &rest[..end];
    let body = rest[end + 5..].trim_matches('\n').to_string();

    let yaml = quote_numeric_references(yaml);
    let fm: FrontmatterRaw = noyalib::from_str_with_config(&yaml, &FM_PARSER).map_err(|error| {
        let mut diagnostic = format!("invalid YAML frontmatter ({:?})", error.kind());
        if let Some(location) = error.location() {
            diagnostic.push_str(&format!(
                " at frontmatter line {}, column {}",
                location.line(),
                location.column()
            ));
        }
        (MdError::Frontmatter(error.to_string()), diagnostic)
    })?;

    if fm
        .color
        .as_deref()
        .is_some_and(|color| !crate::domain::COLOR_NAMES.contains(&color))
    {
        let diagnostic = "color must be a palette identifier";
        return Err((MdError::Frontmatter(diagnostic.into()), diagnostic.into()));
    }

    Ok((
        Frontmatter {
            resource_reference: match fm.resource_reference {
                Some(noyalib::Value::String(reference)) => Some(reference),
                _ => None,
            },
            id: fm.id,
            source: fm.source,
            title: fm.title,
            created_at: fm.created,
            published_at: fm.published,
            updated_at: fm.updated,
            imported_at: fm.imported,
            summary: fm.summary,
            note: fm.note,
            annotations: fm.annotations.into_iter().map(Into::into).collect(),
            threshold: fm.threshold,
            tags: fm.tags,
            is_unread: fm.is_unread,
            color: fm.color,
            favicon: fm.favicon,
            entities: fm.entities,
        },
        body,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_roundtrip_between_frontmatter_and_native_payloads() {
        let references = vec![
            Reference::Entry {
                id: "entry-1".into(),
            },
            Reference::Annotation {
                id: "annotation-1".into(),
                article_id: Some("entry-1".into()),
            },
        ];
        let raw = doc(
            "title: Topic\nitems:\n- type: entry\n  id: entry-1\n- type: annotation\n  id: annotation-1\n  reference: entry-1",
        );
        let parsed = parse_frontmatter(&raw).unwrap();
        assert_eq!(parsed.entities, references);
        let topic = md_to_topic(Markdown {
            id: "topic".into(),
            fm: parsed,
            body: String::new(),
        });
        assert_eq!(topic.members, references);

        let native = serde_json::to_value(&references).unwrap();
        assert_eq!(
            native,
            serde_json::json!([
                { "__kind": "entry", "id": "entry-1" },
                { "__kind": "annotation", "id": "annotation-1", "articleId": "entry-1" }
            ])
        );
        assert_eq!(
            serde_json::from_value::<Vec<Reference>>(native).unwrap(),
            references
        );

        let stored = serialize_references(&references).unwrap();
        assert_eq!(
            stored,
            serde_json::json!([
                { "type": "entry", "id": "entry-1" },
                { "type": "annotation", "id": "annotation-1", "reference": "entry-1" }
            ])
        );
        let patched = patch_document(&raw, &[("items", stored)], None).unwrap();
        assert_eq!(
            test_frontmatter_values(&patched),
            test_frontmatter_values(&raw)
        );
        assert_eq!(parse_frontmatter(&patched).unwrap().entities, references);
    }

    #[test]
    fn legacy_annotation_references_without_article_ids_keep_their_identity() {
        for locator in ["", "\n  reference: ''"] {
            let raw = doc(&format!(
                "items:\n- type: annotation\n  id: highlight{locator}"
            ));
            let references = parse_frontmatter(&raw).unwrap().entities;
            assert_eq!(
                references,
                vec![Reference::Annotation {
                    id: "highlight".into(),
                    article_id: None,
                }]
            );
            let stored = serialize_references(&references).unwrap();
            let patched = patch_document(&raw, &[("items", stored)], None).unwrap();
            assert_eq!(parse_frontmatter(&patched).unwrap().entities, references);
        }
    }

    #[test]
    fn unquoted_numeric_looking_annotation_references_read_back_as_written() {
        let ids = [
            "118256e93615",
            "20e591422251",
            "29688640e516",
            "012345678901",
            "123456789012",
        ];
        for id in ids {
            // An entry member has no reference; the members after it must still be read as written.
            for layout in [
                format!(
                    "items:\n- type: entry\n  id: e\n- type: annotation\n  id: a\n  reference: {id}"
                ),
                format!(
                    "items:\n- {{type: entry, id: e}}\n- {{type: annotation, id: a, reference: {id}}}"
                ),
            ] {
                let raw = doc(&layout);
                let references = parse_frontmatter(&raw).unwrap().entities;
                let expected = vec![
                    Reference::Entry { id: "e".into() },
                    Reference::Annotation {
                        id: "a".into(),
                        article_id: Some(id.into()),
                    },
                ];
                assert_eq!(references, expected, "{layout}");
                let patched = patch_document(&raw, &[("title", "T".into())], None).unwrap();
                assert_eq!(parse_frontmatter(&patched).unwrap().entities, expected);
            }
        }
    }

    #[test]
    fn reference_adapters_preserve_the_supported_topic_member_shapes() {
        let entry = parse_frontmatter(&doc(
            "items:\n- type: entry\n  id: entry\n  reference: null",
        ))
        .unwrap();
        assert_eq!(
            entry.entities,
            vec![Reference::Entry { id: "entry".into() }]
        );
        for member in [
            "type: unknown\n  id: member",
            "type: note\n  id: member",
            "__kind: entry\n  id: member",
            "type: entry",
            "type: annotation\n  id: member\n  reference: null",
        ] {
            assert!(
                parse_frontmatter(&doc(&format!("items:\n- {member}"))).is_err(),
                "{member}"
            );
        }
        let note = Reference::Note { id: "note".into() };
        assert_eq!(
            serde_json::from_value::<Reference>(serde_json::to_value(&note).unwrap()).unwrap(),
            note
        );
        assert!(serialize_references(&[note]).is_err());
    }

    #[test]
    fn reading_state_comes_only_from_the_dedicated_field() {
        for (fields, expected) in [
            ("tags: [unread]", false),
            ("is_unread: true", true),
            ("is_unread: false\ntags: [unread]", false),
            ("title: Manually supplied", false),
        ] {
            let fm = parse_frontmatter(&doc(fields)).unwrap();
            let entry = md_to_entry(Markdown {
                id: "entry".into(),
                fm,
                body: String::new(),
            });
            assert_eq!(entry.is_unread, expected, "{fields}");
        }
        let saved = patch_document(&doc("is_unread: false\ntags: [research]"), &[], None).unwrap();
        assert!(!test_frontmatter_values(&saved).contains_key("is_unread"));
        assert_eq!(parse_frontmatter(&saved).unwrap().tags, vec!["research"]);
    }

    #[test]
    fn frontmatter_edits_preserve_siblings_and_escape_multiline_values() {
        let raw = "---\nsource: https://example.com/a\nsummary: |\n  Old summary\n# Keep this comment\ntags: [research]\ncustom: {nested: [one, two]}\n---\n\nBody\n\n";
        let summary = "New summary\n---\ntags: [injected]\n";
        let patched =
            patch_document(raw, &[("summary", serde_json::json!(summary))], None).unwrap();
        let (fm, _) = parse_document(&patched).unwrap();
        assert_eq!(fm.summary.as_deref(), Some(summary));
        assert_eq!(fm.tags, vec!["research"]);
        assert_eq!(
            test_frontmatter_values(&patched)["custom"],
            test_frontmatter_values(raw)["custom"]
        );
        assert!(patched.ends_with("---\n\nBody\n\n"));
    }

    #[test]
    fn summary_carriage_returns_roundtrip_without_changing_other_fields() {
        let raw =
            "---\nsource: https://example.org/a\ntitle: Saved\ntags: [research]\n---\n\nBody\n\n";
        for summary in [
            "First\r<br/>\nSecond",
            "First\r\nSecond\r\n",
            "First\rSecond",
            "Quote: \"text\"\r<br/>\n\r<br/>\nLast\n\n",
        ] {
            let saved =
                patch_document(raw, &[("summary", serde_json::json!(summary))], None).unwrap();
            let mut expected = test_frontmatter_values(raw);
            expected.insert("summary".into(), noyalib::Value::String(summary.into()));
            assert_eq!(test_frontmatter_values(&saved), expected);
            assert!(saved.ends_with("---\n\nBody\n\n"));
        }
    }

    #[test]
    fn frontmatter_edits_keep_the_strict_anchor_policy() {
        let raw = "---\nsource: https://example.com/a\ncustom: &secret [one, two]\nother: *secret\n---\nBody\n";
        assert!(patch_document(raw, &[("title", serde_json::json!("New"))], None).is_err());
    }

    fn doc(fm: &str) -> String {
        format!("---\n{fm}\n---\n\nbody\n")
    }

    #[test]
    fn parses_frontmatter_ending_in_a_block_sequence() {
        let raw = doc(
            "source: https://example.com/x\ntitle: T\ncreated: '2026-01-01'\n\
             annotations:\n  - id: a1\n    text:\n      - hi\n    \
             occurrence:\n      - 0\n    color: red\n    created_at: '2026-01-01'",
        );
        let (fm, body) = parse_document(&raw).expect("valid frontmatter parses");
        assert_eq!(fm.title, "T");
        assert_eq!(fm.annotations.len(), 1);
        assert_eq!(body, "body");
        let article = md_to_article(Markdown {
            id: "entry".into(),
            fm,
            body,
        });
        let payload = serde_json::to_value(article).unwrap();
        assert_eq!(payload["is_saved"], true);
        assert_eq!(payload["annotations"][0]["is_saved"], true);
    }

    #[test]
    fn rejects_anchors_and_aliases() {
        let raw = doc("title: &a hello\nsource: *a");
        assert!(matches!(parse_document(&raw), Err(MdError::Frontmatter(_))));
    }

    #[test]
    fn rejects_alias_expansion_bomb() {
        // Nested-alias ladder (billion-laughs class): must be rejected.
        let mut fm = String::from("a0: &a0 x\n");
        for i in 1..=8 {
            let p = format!("*a{}", i - 1);
            fm.push_str(&format!(
                "a{i}: &a{i} [{p},{p},{p},{p},{p},{p},{p},{p},{p},{p}]\n"
            ));
        }
        fm.push_str("title: last");
        assert!(parse_document(&doc(&fm)).is_err());
    }

    #[test]
    fn rejects_deeply_nested_frontmatter() {
        // Recursion-depth guard (the non-alias half of the billion-laughs class):
        // a pathologically deep structure must be rejected by the parser's depth
        // limit, not recursed into. Depth far exceeds any sane limit, so a bounded
        // parser errors early; an unbounded one would recurse (and could overflow).
        let depth = 50_000;
        let nested = format!("title: {}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(parse_document(&doc(&nested)).is_err());
    }

    #[test]
    fn parses_a_real_serde_yaml_written_file() {
        // A file as serde_yaml 0.9 wrote it: unquoted RFC3339 dates, an
        // `aliases:` field (a key literally named "aliases", NOT a YAML alias),
        // HTML in `summary`. Must still parse under strict() + DenyAnchors.
        let raw = "---\n\
            source: https://thewrap.com/x\n\
            title: 'Rob Bonta Rebuffs FCC'\n\
            aliases:\n- 'Rob Bonta Rebuffs FCC'\n\
            created: 2026-07-16T11:31:50.924447+00:00\n\
            published: 2026-07-16T02:03:31+00:00\n\
            updated: 2026-07-16T05:49:57+00:00\n\
            summary: '<p>\"Spinning off one channel\" the AG adds</p>'\n\
            tags:\n- unread\n\
            ---\n\n\
            body\n";
        let (fm, _body) = parse_document(raw).expect("real serde_yaml file parses");
        assert_eq!(fm.created_at, "2026-07-16T11:31:50.924447+00:00");
        assert_eq!(fm.tags, vec!["unread".to_string()]);
        assert!(fm.summary.unwrap().contains("Spinning off"));
    }

    #[test]
    fn missing_delimiters_is_a_delimiter_error() {
        assert!(matches!(
            parse_document("no frontmatter here"),
            Err(MdError::Delimiter)
        ));
    }
}
