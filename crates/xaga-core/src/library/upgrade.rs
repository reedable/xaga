//! Explicit library conversion shared by the app and CLI.
//! Migration file writes preserve unrelated source bytes under the whole-library
//! lock. Unlike runtime writes they bypass current-document normalization; their
//! strict directory-fsync failures remain reported. See docs/library_upgrade.md.
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

use crate::embeddings::db::{filter, rows};
use crate::{atom::FeedHtml, embeddings::EmbeddingsDb, fs::FileLock, library};
use futures::StreamExt;
use noyalib::{ParserConfig, Value, policy::DenyAnchors};

use crate::fs::MAX_MD_BYTES;

mod comments;
mod feed_html;
#[cfg(test)]
mod saved_text_tests;
mod titles;
mod topic_tags;
mod user_text;
// Bound SQL expression size and cache commits at the multi-million-entry target.
const CACHE_BATCH_SIZE: usize = 1024;
// Match the service's periodic maintenance pattern, counting conversion batch operations.
const MAINTENANCE_BATCHES: usize = 100;

pub(super) type Error = Box<dyn std::error::Error + Send + Sync>;

// Scoped to the exact file/library path so parallel failure tests cannot affect
// each other. Production checkpoints compile down to an infallible no-op.
pub(super) fn checkpoint(path: &Path, phase: &str) -> Result<(), Error> {
    #[cfg(test)]
    if faults()
        .lock()
        .unwrap()
        .remove(&(path.to_owned(), phase.to_owned()))
    {
        return Err(format!("injected failure at {phase}").into());
    }
    let _ = (path, phase);
    Ok(())
}
#[cfg(test)]
pub(super) fn faults()
-> &'static std::sync::Mutex<std::collections::HashSet<(std::path::PathBuf, String)>> {
    static FAULTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<(std::path::PathBuf, String)>>,
    > = std::sync::OnceLock::new();
    FAULTS.get_or_init(Default::default)
}

#[derive(Debug, Default, Clone, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct UpgradeReport {
    pub converted: usize,
    pub unchanged: usize,
    pub reconciled: usize,
    /// Article files left as they were because of a conflicting `comment` in them,
    /// relative to the library. They do not hold up the upgrade.
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}

struct Conversion {
    rendered: Option<String>,
    is_unread: bool,
    color: Option<String>,
    has_comment: bool,
    tags: Vec<String>,
}

/// Significant CST tokens with byte ranges. Scalar tokens can include trailing
/// whitespace; leave that trivia and sibling comments outside migration edits.
fn migration_tokens(
    node: &noyalib::cst::GreenNode,
    source: &str,
    offset: usize,
    tokens: &mut Vec<(noyalib::cst::SyntaxKind, usize, usize)>,
) {
    use noyalib::cst::{GreenChild, SyntaxKind};
    let mut cursor = offset;
    for child in node.children() {
        match child {
            GreenChild::Node(node) => migration_tokens(node, source, cursor, tokens),
            GreenChild::Token { kind, .. }
                if !matches!(
                    kind,
                    SyntaxKind::Whitespace | SyntaxKind::Newline | SyntaxKind::Comment
                ) =>
            {
                let end = cursor + source[cursor..cursor + child.text_len()].trim_end().len();
                tokens.push((*kind, cursor, end));
            }
            _ => {}
        }
        cursor += child.text_len();
    }
}

/// Edit only migration-owned fields, retaining every unrelated source byte.
/// noyalib 0.0.15's path-shaped edits truncate indentless sequences and cannot
/// remove multiline values. Use typed parser spans and CST token boundaries,
/// and fully parse each edit before the next operation can access a lazy cache.
fn patch_migration_fields(
    yaml: &str,
    fields: &BTreeMap<String, Value>,
    keys: &[&str],
) -> Result<String, Error> {
    use noyalib::cst::SyntaxKind;
    let config = ParserConfig::strict().with_policy(DenyAnchors);
    let mut rendered = format!("{yaml}\n");
    for key in keys {
        let document = noyalib::cst::parse_document(&rendered)?;
        let spans: BTreeMap<String, noyalib::Spanned<Value>> =
            noyalib::from_str_with_config(&rendered, &config)?;
        let mut tokens = Vec::new();
        migration_tokens(document.syntax(), &rendered, 0, &mut tokens);
        if let Some(span) = spans.get(*key) {
            let start = span.start.index();
            let end = tokens
                .iter()
                .filter(|(_, token_start, token_end)| {
                    *token_start >= start && *token_end <= span.end.index()
                })
                .map(|(_, _, end)| *end)
                .last()
                .unwrap_or(start);
            if let Some(value) = fields.get(*key) {
                let fragment = serde_json::to_string(value)?;
                let on_own_line = rendered[..start]
                    .rsplit('\n')
                    .next()
                    .is_some_and(|prefix| prefix.trim().is_empty());
                let replacement = if on_own_line {
                    format!("  {fragment}")
                } else {
                    fragment
                };
                rendered.replace_range(start..end, &replacement);
            } else {
                let colon = tokens
                    .iter()
                    .rposition(|(kind, at, _)| *kind == SyntaxKind::ColonIndicator && *at < start)
                    .ok_or("migration field has no key separator")?;
                let (_, mut entry_start, key_end) = *tokens
                    .get(colon.wrapping_sub(1))
                    .ok_or("migration field has no key")?;
                let stored_key: String =
                    noyalib::from_str_with_config(&rendered[entry_start..key_end], &config)?;
                if stored_key != *key {
                    return Err("migration key span mismatch".into());
                }
                let mut entry_end = end;
                // Flow mappings need one adjoining comma removed with the entry.
                if let Some((SyntaxKind::Comma, _, comma_end)) =
                    tokens.iter().find(|(_, at, _)| *at >= end)
                {
                    entry_end = *comma_end;
                } else if let Some((SyntaxKind::Comma, comma_start, _)) =
                    tokens.iter().rev().find(|(_, _, at)| *at <= entry_start)
                {
                    entry_start = *comma_start;
                }
                rendered.replace_range(entry_start..entry_end, "");
                if spans.len() == 1
                    && tokens
                        .first()
                        .is_none_or(|(kind, _, _)| *kind != SyntaxKind::OpenBrace)
                {
                    rendered.push_str("{}\n");
                }
            }
        } else if let Some(value) = fields.get(*key) {
            let fragment = serde_json::to_string(value)?;
            if matches!(tokens.first(), Some((SyntaxKind::OpenBrace, _, _))) {
                let close = tokens
                    .iter()
                    .rposition(|(kind, _, _)| *kind == SyntaxKind::CloseBrace)
                    .ok_or("root mapping has no closing brace")?;
                let comma = if spans.is_empty()
                    || (close > 0 && tokens[close - 1].0 == SyntaxKind::Comma)
                {
                    ""
                } else {
                    ","
                };
                rendered.insert_str(
                    tokens[close].1,
                    &format!("{comma}{}: {fragment}", serde_json::to_string(key)?),
                );
            } else {
                // noyalib 0.0.15 spans a block sequence written at its key's column as its first
                // `-` only, so `insert_entry` after such a last value splices into that sequence's
                // first item. A new key after the whole document closes every nested scope instead.
                let indent = rendered
                    .lines()
                    .find(|line| {
                        let content = line.trim_start();
                        !content.is_empty() && !content.starts_with('#')
                    })
                    .map_or(0, |line| line.len() - line.trim_start().len());
                if !rendered.ends_with('\n') {
                    rendered.push('\n');
                }
                rendered.push_str(&format!("{}{key}: {fragment}\n", " ".repeat(indent)));
            }
        }
        let _: BTreeMap<String, Value> = noyalib::from_str_with_config(&rendered, &config)?;
    }
    Ok(rendered)
}

/// Existing boolean state wins over the legacy marker; read state is omission.
#[cfg(test)]
fn convert(raw: &str) -> Result<Conversion, Error> {
    convert_legacy(raw, true)
}

fn convert_legacy(raw: &str, convert_reading_state: bool) -> Result<Conversion, Error> {
    let trimmed = raw.trim_start();
    let prefix = &raw[..raw.len() - trimmed.len()];
    let rest = trimmed
        .strip_prefix("---\n")
        .ok_or("missing opening frontmatter delimiter")?;
    let end = rest
        .find("\n---\n")
        .ok_or("missing closing frontmatter delimiter")?;
    let config = ParserConfig::strict().with_policy(DenyAnchors);
    let mut fields: BTreeMap<String, Value> = noyalib::from_str_with_config(&rest[..end], &config)?;
    let tags: Vec<String> = match fields.get("tags") {
        Some(value) => noyalib::from_value(value)?,
        None => Vec::new(),
    };
    let legacy_unread = convert_reading_state && tags.iter().any(|tag| tag == "unread");
    let legacy_bookmark = tags.iter().any(|tag| tag == "bookmark");
    let existing_color = match fields.get("color") {
        Some(Value::String(value)) if crate::types::COLOR_NAMES.contains(&value.as_str()) => {
            Some(value.clone())
        }
        Some(Value::Null) | None => None,
        Some(_) => return Err("color must be an annotation palette identifier".into()),
    };
    let color = existing_color.or_else(|| legacy_bookmark.then(|| "blue".into()));
    let existing: Option<bool> = match fields.get("is_unread") {
        Some(Value::Bool(value)) => Some(*value),
        Some(Value::Null) | None => None,
        Some(_) => return Err("is_unread must be a boolean".into()),
    };
    let is_unread = existing.unwrap_or(legacy_unread);
    let has_comment =
        matches!(fields.get("comment"), Some(Value::String(comment)) if !comment.is_empty());
    if !legacy_unread
        && !legacy_bookmark
        && existing != Some(false)
        && fields.get("color") != Some(&Value::Null)
    {
        return Ok(Conversion {
            rendered: None,
            is_unread,
            color,
            has_comment,
            tags,
        });
    }
    if legacy_unread || legacy_bookmark {
        fields.insert(
            "tags".into(),
            noyalib::to_value(
                &tags
                    .iter()
                    .filter(|tag| {
                        (!convert_reading_state || tag.as_str() != "unread")
                            && tag.as_str() != "bookmark"
                    })
                    .collect::<Vec<_>>(),
            )?,
        );
    }
    if is_unread {
        fields.insert("is_unread".into(), Value::Bool(true));
    } else {
        fields.remove("is_unread");
    }
    if let Some(value) = &color {
        fields.insert("color".into(), Value::String(value.clone()));
    } else {
        fields.remove("color");
    }
    // Apply the same unsupported-field removal rule as ordinary Markdown writes.
    fields.remove("images");
    let yaml = patch_migration_fields(
        &rest[..end],
        &fields,
        &["tags", "is_unread", "color", "images"],
    )?;
    let rendered = format!(
        "{prefix}---\n{}\n---\n{}",
        yaml.trim_end_matches('\n'),
        &rest[end + 5..]
    );
    // Validate the complete result using the same strict YAML boundary before writing.
    let output = rendered.trim_start().strip_prefix("---\n").unwrap();
    let output_end = output.find("\n---\n").ok_or("invalid output delimiters")?;
    let _: BTreeMap<String, Value> = noyalib::from_str_with_config(&output[..output_end], &config)?;
    Ok(Conversion {
        rendered: Some(rendered),
        is_unread,
        color,
        has_comment,
        tags: tags
            .into_iter()
            .filter(|t| (!convert_reading_state || t != "unread") && t != "bookmark")
            .collect(),
    })
}

fn read_bounded(path: &Path) -> Result<String, Error> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_MD_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MD_BYTES {
        return Err("article exceeds the 12 MiB read limit".into());
    }
    Ok(String::from_utf8(bytes)?)
}

pub(super) fn read_capped(path: &Path) -> Result<String, Error> {
    let raw = read_bounded(path)?;
    let rest = raw
        .trim_start_matches('\u{feff}')
        .trim_start()
        .strip_prefix("---\n")
        .ok_or("missing frontmatter")?;
    let end = rest.find("\n---").ok_or("missing closing frontmatter")?;
    crate::md::validate_identity_yaml(&rest[..end], path)?;
    Ok(raw)
}

pub(super) fn patch_favicon(raw: &str, reference: &str) -> Result<String, Error> {
    patch_string_field(raw, "favicon", reference)
}

fn patch_string_field(raw: &str, key: &str, value: &str) -> Result<String, Error> {
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let rest = trimmed.strip_prefix("---\n").ok_or("missing frontmatter")?;
    let end = rest.find("\n---").ok_or("missing closing frontmatter")?;
    let mut fields = BTreeMap::new();
    fields.insert(key.into(), Value::String(value.into()));
    let yaml = patch_migration_fields(&rest[..end], &fields, &[key])?;
    let prefix = if raw.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    Ok(format!(
        "{prefix}---\n{}{tail}",
        yaml.trim_end_matches('\n'),
        tail = &rest[end..]
    ))
}

/// Sibling temp + fsync + rename + directory fsync, under the library lock.
pub(super) fn write_atomic(path: &Path, raw: &str, _lock: &FileLock) -> Result<(), Error> {
    let parent = path.parent().ok_or("article has no parent directory")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(raw.as_bytes())?;
    temp.as_file().sync_all()?;
    checkpoint(path, "before_replace")?;
    temp.persist(path)?;
    checkpoint(path, "after_replace")?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

/// Update only existing cache rows, preserving vectors, memberships and all other
/// columns. Missing rows remain reconstructible by normal recovery.
type EntryState = (String, bool, Option<String>, bool, Vec<String>);

async fn reconcile(
    table: &lancedb::Table,
    states: &[EntryState],
    registry: &crate::tags::Tags,
    _lock: &FileLock,
) -> Result<usize, Error> {
    use arrow_array::builder::{ListBuilder, StringBuilder};
    use arrow_array::{
        ArrayRef, BooleanArray, RecordBatch, RecordBatchIterator, RecordBatchReader, StringArray,
    };
    use arrow_schema::{DataType, Field, Schema};
    use std::sync::Arc;
    if states.is_empty() {
        return Ok(0);
    }
    let resolver = registry.resolver();
    let mut resolved = Vec::with_capacity(states.len());
    for (id, unread, color, has_comment, names) in states {
        if color
            .as_deref()
            .is_some_and(|value| !crate::types::COLOR_NAMES.contains(&value))
        {
            return Err("color must be an annotation palette identifier".into());
        }
        resolved.push((
            id.as_str(),
            *unread,
            color.as_deref().unwrap_or_default(),
            *has_comment,
            resolver.resolve(names)?,
        ));
    }
    // Partial-schema merge updates only the supplied columns, with inserts and
    // deletes disabled. Diverse tag sets still commit once per bounded batch.
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Utf8, false),
        Field::new("kind", DataType::Utf8, false),
        Field::new("is_unread", DataType::Boolean, false),
        Field::new("color", DataType::Utf8, false),
        Field::new("has_comment", DataType::Boolean, true),
        Field::new(
            "tags",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            false,
        ),
    ]));
    let mut tags = ListBuilder::new(StringBuilder::new());
    for (.., ids) in &resolved {
        for id in ids {
            tags.values().append_value(id);
        }
        tags.append(true);
    }
    let columns: Vec<ArrayRef> = vec![
        Arc::new(StringArray::from(
            resolved.iter().map(|row| row.0).collect::<Vec<_>>(),
        )),
        Arc::new(StringArray::from(vec!["entry"; resolved.len()])),
        Arc::new(BooleanArray::from(
            resolved.iter().map(|row| row.1).collect::<Vec<_>>(),
        )),
        Arc::new(StringArray::from(
            resolved.iter().map(|row| row.2).collect::<Vec<_>>(),
        )),
        Arc::new(BooleanArray::from(
            resolved.iter().map(|row| row.3).collect::<Vec<_>>(),
        )),
        Arc::new(tags.finish()),
    ];
    let batch = RecordBatch::try_new(schema.clone(), columns)?;
    let reader: Box<dyn RecordBatchReader + Send> =
        Box::new(RecordBatchIterator::new(vec![Ok(batch)], schema));
    let mut merge = table.merge_insert(&["id", "kind"]);
    merge.when_matched_update_all(None);
    let result = merge.execute(reader).await?;
    Ok(result.num_updated_rows as usize)
}

/// Transfer each reference durably before stripping its legacy marker. This
/// sequencing remains safe after any individual file or store commit is interrupted.
async fn convert_pins(dir: &Path, lock: &FileLock) -> Result<Vec<String>, Error> {
    let mut errors = Vec::new();
    use crate::favorites::{FavoriteTarget, Favorites};
    let mut favorites = Favorites::read(dir).await?;
    for (folder, extension, kind) in [
        (None, "md", "entry"),
        (Some(library::topics_dir(dir)), "md", "topic"),
        (Some(library::feeds_dir(dir)), "atom", "feed"),
    ] {
        let mut paths = if let Some(folder) = folder {
            let entries = match fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    errors.push(format!("{}: {error}", folder.display()));
                    continue;
                }
            };
            futures::stream::iter(entries.map(|entry| entry.map(|entry| entry.path()))).boxed()
        } else {
            library::scan_entry_paths(dir).boxed()
        };
        while let Some(path) = paths.next().await {
            let result = (|| -> Result<(), Error> {
                let path = path?;
                if path.extension().is_none_or(|ext| ext != extension) {
                    return Ok(());
                }
                let id = path
                    .file_stem()
                    .and_then(|id| id.to_str())
                    .ok_or("non-UTF-8 target id")?
                    .to_owned();
                let target = match kind {
                    "entry" => FavoriteTarget::Entry { id },
                    "topic" => FavoriteTarget::Topic { id },
                    _ => FavoriteTarget::Feed { id },
                };
                target.validate()?;
                if !fs::symlink_metadata(&path)?.file_type().is_file() {
                    return Err(format!("{}: expected regular file", path.display()).into());
                }
                let converted = (|| -> Result<Option<String>, Error> {
                    if kind == "feed" {
                        // Stored Atom feeds use the same read contract as runtime
                        // feed persistence; the Markdown cap does not apply to XML.
                        let raw = fs::read_to_string(&path)?;
                        let saved = crate::atom::parse_atom(&raw)?;
                        crate::atom::resolve_local_id(&saved, &path)?;
                        convert_feed_pin(&raw)?
                            .map(|rendered| {
                                let mut atom = crate::atom::parse_atom(&rendered)?;
                                crate::atom::ensure_local_id(&mut atom, &path)?;
                                Ok(String::from_utf8(crate::atom::atom_to_xml(&atom)?)?)
                            })
                            .transpose()
                    } else {
                        convert_markdown_pin(&read_capped(&path)?)
                    }
                })()
                .map_err(|error| format!("{}: {error}", path.display()))?;
                if let Some(rendered) = converted {
                    if !favorites.contains(&target) {
                        favorites.favorites.push(target.into());
                        // The ordinary parser validates identities, duplicate membership and encoding.
                        let yaml = favorites.serialize()?;
                        write_atomic(&library::favorites_path(dir), &yaml, lock)?;
                        checkpoint(&path, "pins_committed")?;
                    }
                    write_atomic(&path, &rendered, lock)?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                errors.push(error.to_string());
            }
        }
    }
    Ok(errors)
}

fn convert_feed_pin(raw: &str) -> Result<Option<String>, Error> {
    let mut atom = crate::atom::parse_atom(raw)?;
    let before = atom.categories().len();
    atom.categories.retain(|category| {
        !(category.term() == "pinned" && category.scheme() == Some("https://xaga.app/ns/tag"))
    });
    if atom.categories().len() == before {
        return Ok(None);
    }
    Ok(Some(String::from_utf8(crate::atom::atom_to_xml(&atom)?)?))
}

fn convert_markdown_pin(raw: &str) -> Result<Option<String>, Error> {
    let trimmed = raw.trim_start();
    let prefix = &raw[..raw.len() - trimmed.len()];
    let rest = trimmed.strip_prefix("---\n").ok_or("missing frontmatter")?;
    let end = rest.find("\n---\n").ok_or("missing closing delimiter")?;
    let config = ParserConfig::strict().with_policy(DenyAnchors);
    let mut fields: BTreeMap<String, Value> = noyalib::from_str_with_config(&rest[..end], &config)?;
    let tags: Vec<String> = fields
        .get("tags")
        .map(noyalib::from_value)
        .transpose()?
        .unwrap_or_default();
    if !tags.iter().any(|tag| tag == "pinned") {
        return Ok(None);
    }
    fields.insert(
        "tags".into(),
        noyalib::to_value(
            &tags
                .into_iter()
                .filter(|tag| tag != "pinned")
                .collect::<Vec<_>>(),
        )?,
    );
    let yaml = patch_migration_fields(&rest[..end], &fields, &["tags"])?;
    Ok(Some(format!(
        "{prefix}---\n{}\n---\n{}",
        yaml.trim_end_matches('\n'),
        &rest[end + 5..]
    )))
}

async fn migrate_resource_references(
    dir: &Path,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
) {
    let reference_version = library::LibraryVersion::new(0, 28);
    if !report.errors.is_empty()
        || target < reference_version
        || source.is_some_and(|version| version >= reference_version)
    {
        return;
    }
    if let Err(error) = library::check_trash_entry_roots(dir) {
        report
            .errors
            .push(format!("PDF references in Trash: {error}"));
        return;
    }
    for root in [dir.to_owned(), library::trash_dir(dir)] {
        match crate::persistence::pdfs::list_stored_stems(&root).await {
            Ok(stems) => {
                for id in stems {
                    match migrate_resource_reference(&root, &id, lock) {
                        Ok(true) => report.converted += 1,
                        Ok(false) => {}
                        Err(error) => report
                            .errors
                            .push(format!("PDF reference for {id}: {error}")),
                    }
                }
            }
            Err(error) => report
                .errors
                .push(format!("PDF inventory at {}: {error}", root.display())),
        }
    }
}

/// `metadata/favorites.yaml` replaced `metadata/pins.yaml` in 0.33. The new file is
/// complete before the old one is deleted, so an interrupted rename can run again.
async fn rename_favorites_store(
    dir: &Path,
    lock: &FileLock,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
) {
    if !report.errors.is_empty() || target < library::LibraryVersion::new(0, 33) {
        return;
    }
    let result = async {
        let old = library::legacy_favorites_path(dir);
        if !old.try_exists()? {
            return Ok(false);
        }
        let new = library::favorites_path(dir);
        if !new.try_exists()? {
            let favorites = crate::favorites::Favorites::read(dir).await?;
            write_atomic(&new, &favorites.serialize()?, lock)?;
            checkpoint(&new, "favorites_renamed")?;
        }
        fs::remove_file(&old)?;
        Ok::<_, Error>(true)
    }
    .await;
    match result {
        Ok(true) => report.converted += 1,
        Ok(false) => {}
        Err(error) => report
            .errors
            .push(format!("favorites store: {error}; rerun library upgrade")),
    }
}

/// The index records which articles have a comment since 0.34. The next recovery corrects
/// the record too, so a file or an index that cannot be read does not hold up the upgrade.
async fn record_comments(
    location: &library::LibraryLocation,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
) {
    let dir = location.root();
    let comment_version = library::LibraryVersion::new(0, 34);
    if !report.errors.is_empty()
        || target < comment_version
        || source.is_some_and(|version| version >= comment_version)
        || !library::index_path(location).is_dir()
    {
        return;
    }
    let result = async {
        checkpoint(dir, "comments")?;
        let db = EmbeddingsDb::open_writer(location, lock).await?;
        let mut commented = Vec::with_capacity(CACHE_BATCH_SIZE);
        let mut recorded = 0;
        let trash = library::trash_dir(dir);
        library::check_trash_entry_roots(dir)?;
        let documents =
            library::scan_entry_documents(dir).chain(library::scan_entry_documents(&trash));
        futures::pin_mut!(documents);
        while let Some(document) = documents.next().await {
            let (path, selected) = document?;
            if !selected {
                continue;
            }
            let parsed = read_capped(&path)
                .and_then(|raw| Ok(crate::md::parse_document(&raw)?.0.comment.is_some()));
            match parsed {
                Ok(true) => commented.push(crate::util::entity_id(&path)),
                Ok(false) => {}
                Err(error) => log::warn!("comment of an article was not recorded: {error}"),
            }
            if commented.len() == CACHE_BATCH_SIZE {
                db.update_comment_batch(&commented, true).await?;
                recorded += commented.len();
                commented.clear();
            }
        }
        db.update_comment_batch(&commented, true).await?;
        Ok::<_, Error>(recorded + commented.len())
    }
    .await;
    match result {
        Ok(recorded) => report.reconciled += recorded,
        Err(error) => log::warn!("comments were left for recovery to record: {error}"),
    }
}

/// Date range and Document type left Smart Folder criteria in 0.29.
async fn retire_smart_folder_criteria(
    dir: &Path,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
) {
    let version = library::LibraryVersion::new(0, 29);
    if !report.errors.is_empty()
        || target < version
        || source.is_some_and(|source| source >= version)
    {
        return;
    }
    let path = library::smart_folders_path(dir);
    let result = async {
        let Some(bytes) = crate::smart_folders::without_retired_criteria(dir).await? else {
            return Ok(false);
        };
        checkpoint(&path, "smart_folder_criteria")?;
        write_atomic(&path, std::str::from_utf8(&bytes)?, lock)?;
        Ok::<_, Error>(true)
    }
    .await;
    match result {
        Ok(true) => report.converted += 1,
        Ok(false) => {}
        Err(error) => report.errors.push(format!(
            "Smart Folder criteria: {error}; rerun library upgrade"
        )),
    }
}

/// Reading History moved from one file per visit to a single file in 0.32.
async fn convert_history_visits(
    dir: &Path,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
) {
    let version = library::LibraryVersion::new(0, 32);
    if !report.errors.is_empty()
        || target < version
        || source.is_some_and(|source| source >= version)
    {
        return;
    }
    let library = dir.to_owned();
    let result = tokio::task::spawn_blocking(move || {
        library::reading_history::convert_visit_files(&library)
    })
    .await
    .map_err(std::io::Error::other)
    .and_then(|result| result);
    match result {
        Ok(true) => report.converted += 1,
        Ok(false) => {}
        Err(error) => report
            .errors
            .push(format!("Reading History: {error}; rerun library upgrade")),
    }
}

fn migrate_resource_reference(root: &Path, id: &str, lock: &FileLock) -> Result<bool, Error> {
    let Some(path) = library::resolve_entry_path_sync(root, id)? else {
        return Ok(false);
    };
    library::trash::check_parents(root, &path)?;
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err("selected Entry is not a regular file".into());
    }
    let raw = read_capped(&path)?;
    let (frontmatter, _) = crate::md::parse_indexed(&raw, &path)?;
    let reference = library::resource_reference(id);
    if frontmatter.resource_reference.as_deref() == Some(&reference) {
        return Ok(false);
    }
    let rendered = patch_string_field(&raw, "reference", &reference)?;
    crate::md::parse_indexed(&rendered, &path)?;
    checkpoint(&path, "resource_reference")?;
    write_atomic(&path, &rendered, lock)?;
    Ok(true)
}

fn complete_upgrade(
    dir: &Path,
    target: library::LibraryVersion,
    upgrade: library::LibraryUpgrade<'_>,
) -> Result<(), Error> {
    checkpoint(dir, "manifest_complete")?;
    upgrade.complete()?;
    user_text::finish(dir);
    if target >= library::LibraryVersion::new(0, 17) {
        super::retire_legacy_lock(dir);
    }
    Ok(())
}

/// Convert under the caller's exclusive lock. Progress is advisory; only an
/// error-free report means the manifest was completed. No model is loaded.
///
/// `sanitize` runs saved Feed data through DOMPurify, as in a refresh.
pub async fn upgrade_library<F: Future<Output = Result<FeedHtml, String>>>(
    location: &library::LibraryLocation,
    lock: &FileLock,
    target: library::LibraryVersion,
    sanitize: &impl Fn(FeedHtml) -> F,
    progress: impl Fn(UpgradeProgress) + Send + Sync,
) -> UpgradeReport {
    let dir = location.root();
    progress(UpgradeProgress {
        phase: UpgradePhase::Preparing,
        converted: 0,
        unchanged: 0,
        reconciled: 0,
    });
    let mut report = UpgradeReport::default();
    let source_version = match library::LibraryManifest::read(dir) {
        Ok(manifest) => manifest.and_then(|m| m.format_version()),
        Err(e) => {
            report.errors.push(format!("library format: {e}"));
            return report;
        }
    };
    let legacy = source_version.is_none_or(|v| v < library::LibraryVersion::new(0, 13));
    let legacy_reading = source_version.is_none_or(|v| v < library::LibraryVersion::new(0, 10));
    let legacy_pins = source_version.is_none_or(|v| v < library::LibraryVersion::new(0, 11));
    let upgrade = match library::LibraryManifest::begin_upgrade(dir, target, lock) {
        Ok(Some(upgrade)) => upgrade,
        Ok(None) => return report,
        Err(error) => {
            report.errors.push(format!("library format: {error}"));
            return report;
        }
    };

    if target >= library::LibraryVersion::new(0, 17)
        && source_version.is_none_or(|v| v < library::LibraryVersion::new(0, 17))
    {
        if let Err(error) = super::layout::convert(location, lock) {
            report
                .errors
                .push(format!("layout conversion: {error}; rerun library upgrade"));
            return report;
        }
        super::layout::rewrite_favicons(dir, lock, &mut report, &progress).await;
    }

    // First, so that every later step reads comments under their current name.
    comments::rename(dir, lock, source_version, target, &mut report, &progress).await;

    // Optional annotation tags (0.16) and nested favorites (0.15) preserve existing
    // source bytes and parent-ID transition checkpoints. Validate both stores
    // before advancing metadata; ordinary recovery rebuilds derived assignments.
    if source_version.is_some_and(|v| v >= library::LibraryVersion::new(0, 14)) {
        if let Err(error) = crate::favorites::Favorites::read(dir).await {
            report
                .errors
                .push(format!("favorite store: {error}; rerun library upgrade"));
        }
        if let Err(error) = crate::tags::Tags::read(dir).await {
            report
                .errors
                .push(format!("tag store: {error}; rerun library upgrade"));
        }
        if should_migrate_topic_tags(source_version, target) && report.errors.is_empty() {
            migrate_topic_tags(dir, lock, &mut report).await;
        }
        migrate_resource_references(dir, lock, source_version, target, &mut report).await;
        retire_smart_folder_criteria(dir, lock, source_version, target, &mut report).await;
        convert_history_visits(dir, source_version, target, &mut report).await;
        rename_favorites_store(dir, lock, target, &mut report).await;
        record_comments(location, lock, source_version, target, &mut report).await;
        titles::escape(
            location,
            lock,
            source_version,
            target,
            &mut report,
            &progress,
        )
        .await;
        user_text::escape(dir, lock, source_version, target, &mut report, &progress).await;
        feed_html::sanitize(
            location,
            lock,
            source_version,
            target,
            sanitize,
            &mut report,
            &progress,
        )
        .await;
        if report.errors.is_empty() {
            if let Err(error) = complete_upgrade(dir, target, upgrade) {
                report
                    .errors
                    .push(format!("complete library upgrade: {error}"));
            }
        }
        return report;
    }

    // Use the ordinary writer-open boundary to create an absent cache. Conversion
    // itself uses direct, narrowly-scoped cache updates owned by this explicit converter.
    let table = async {
        checkpoint(dir, "cache_open")?;
        let db = EmbeddingsDb::open_writer(location, lock).await?;
        let path = library::index_path(location);
        let connection = lancedb::connect(path.to_str().ok_or("non-UTF-8 cache path")?)
            .execute()
            .await?;
        Ok::<_, Error>((db, connection.open_table("documents").execute().await?))
    }
    .await;
    let (db, table) = match table {
        Ok(pair) => pair,
        Err(error) => {
            report.errors.push(format!("open cache: {error}"));
            return report;
        }
    };
    let remove_legacy_column = async {
        if table
            .schema()
            .await?
            .field_with_name("is_bookmarked")
            .is_ok()
        {
            for index in table.list_indices().await? {
                if index.columns.iter().any(|column| column == "is_bookmarked") {
                    table.drop_index(&index.name).await?;
                }
            }
            table.drop_columns(&["is_bookmarked"]).await?;
        }
        Ok::<_, Error>(())
    }
    .await;
    if let Err(error) = remove_legacy_column {
        report
            .errors
            .push(format!("bookmark schema conversion: {error}"));
        return report;
    }
    if legacy_pins {
        match convert_pins(dir, lock).await {
            Ok(errors) => report.errors.extend(
                errors
                    .into_iter()
                    .map(|e| format!("favorite conversion: {e}; rerun library upgrade")),
            ),
            Err(error) => {
                report.errors.push(format!(
                    "favorite conversion: {error}; rerun library upgrade"
                ));
                return report;
            }
        }
    }
    let favorites = match crate::favorites::Favorites::read(dir).await {
        Ok(favorites) => favorites,
        Err(error) => {
            report.errors.push(format!("favorite store: {error}"));
            return report;
        }
    };
    // Clear the disposable legacy projection before deriving the new membership.
    // No UI favorite discovery reads this cache; retries always reconcile from favorites.yaml.
    let remove_pinned = |tags: &[String]| -> Vec<String> {
        tags.iter()
            .filter(|tag| *tag != "pinned")
            .cloned()
            .collect()
    };
    let pinned = if legacy_pins {
        filter::is_favorite(true).or(filter::has_legacy_tag("pinned"))
    } else {
        filter::is_favorite(true)
    };
    if let Err(error) = rows::update(
        &table,
        pinned,
        &rows::RowUpdate {
            is_favorite: Some(false),
            tags: legacy_pins.then_some(&remove_pinned as _),
            ..Default::default()
        },
        rows::BULK_UPDATE_BATCH_ROWS,
        &|| Ok(()),
    )
    .await
    {
        report
            .errors
            .push(format!("favorite cache cleanup: {error}"));
    }
    for chunk in favorites.targets().chunks(CACHE_BATCH_SIZE) {
        let targets: Vec<_> = chunk
            .iter()
            .filter_map(|target| {
                use crate::favorites::FavoriteTarget;
                use crate::types::Kind;
                let (kind, id) = match target {
                    FavoriteTarget::Entry { id } => (Kind::Entry, id),
                    FavoriteTarget::Feed { id } => (Kind::Feed, id),
                    FavoriteTarget::Topic { id } => (Kind::Topic, id),
                    FavoriteTarget::Site { .. }
                    | FavoriteTarget::SmartFolder { .. }
                    | FavoriteTarget::Tag { .. }
                    | FavoriteTarget::History { .. } => return None,
                };
                Some(filter::kind(kind).and(filter::id(id)))
            })
            .collect();
        if targets.is_empty() {
            continue;
        }
        if let Err(error) = rows::update(
            &table,
            filter::any(targets),
            &rows::RowUpdate {
                is_favorite: Some(true),
                ..Default::default()
            },
            rows::BULK_UPDATE_BATCH_ROWS,
            &|| Ok(()),
        )
        .await
        {
            report
                .errors
                .push(format!("favorite cache reconciliation: {error}"));
        }
    }
    let mut registry = match crate::tags::Tags::read(dir).await {
        Ok(registry) => registry,
        Err(e) => {
            report.errors.push(format!("tag store: {e}"));
            return report;
        }
    };
    if let Err(error) = maintain_cache(&db, &table).await {
        report
            .errors
            .push(format!("cache maintenance: {error}; rerun library upgrade"));
        return report;
    }
    progress(UpgradeProgress::from_report(
        UpgradePhase::Converting,
        &report,
    ));
    let mut batches = 0usize;
    let mut states = Vec::with_capacity(CACHE_BATCH_SIZE);
    let paths = library::scan_entry_paths(dir);
    futures::pin_mut!(paths);
    while let Some(path) = paths.next().await {
        let result = (|| -> Result<(), Error> {
            let path = path?;
            let process = (|| -> Result<(), Error> {
                if !fs::symlink_metadata(&path)?.file_type().is_file() {
                    return Err("expected a regular article file".into());
                }
                let id = path
                    .file_stem()
                    .and_then(|id| id.to_str())
                    .ok_or("non-UTF-8 entry id")?;
                let raw = read_capped(&path)?;
                let conversion = if legacy {
                    convert_legacy(&raw, legacy_reading)?
                } else {
                    let (fm, _) = crate::md::parse_document(&raw)?;
                    Conversion {
                        rendered: None,
                        is_unread: fm.is_unread.unwrap_or(false),
                        has_comment: fm.comment.is_some(),
                        color: fm.color,
                        tags: fm.tags,
                    }
                };
                if let Some(rendered) = conversion.rendered {
                    write_atomic(&path, &rendered, lock)?;
                    checkpoint(&path, "source_converted")?;
                    report.converted += 1;
                } else {
                    report.unchanged += 1;
                }
                states.push((
                    id.to_owned(),
                    conversion.is_unread,
                    conversion.color,
                    conversion.has_comment,
                    conversion.tags,
                ));
                Ok(())
            })();
            process.map_err(|error| format!("{}: {error}", path.display()).into())
        })();
        if let Err(error) = result {
            report
                .errors
                .push(format!("file conversion: {error}; rerun library upgrade"));
        }
        if states.len() >= CACHE_BATCH_SIZE {
            reconcile_report(&table, &mut states, &mut registry, dir, lock, &mut report).await;
            batches += 1;
            progress(UpgradeProgress::from_report(
                UpgradePhase::Converting,
                &report,
            ));
            if batches % MAINTENANCE_BATCHES == 0 {
                if let Err(error) = maintain_cache(&db, &table).await {
                    report
                        .errors
                        .push(format!("cache maintenance: {error}; rerun library upgrade"));
                    return report;
                }
                #[cfg(test)]
                println!(
                    "upgrade_batch_checkpoint files={} cached_rows={} batches={batches}",
                    report.converted + report.unchanged,
                    report.reconciled
                );
            }
        }
    }
    reconcile_report(&table, &mut states, &mut registry, dir, lock, &mut report).await;
    // Remove reserved markers even from stale rows awaiting ordinary recovery.
    // This does not infer or change their boolean reading state.
    if legacy {
        let remove_markers = |tags: &[String]| -> Vec<String> {
            tags.iter()
                .filter(|tag| *tag != "bookmark" && !(legacy_reading && *tag == "unread"))
                .cloned()
                .collect()
        };
        if let Err(error) = rows::update(
            &table,
            filter::has_legacy_tag("unread").or(filter::has_legacy_tag("bookmark")),
            &rows::RowUpdate {
                tags: Some(&remove_markers),
                ..Default::default()
            },
            rows::BULK_UPDATE_BATCH_ROWS,
            &|| Ok(()),
        )
        .await
        {
            report.errors.push(format!(
                "cache legacy-marker cleanup: {error}; rerun library upgrade"
            ));
        }
    }
    // Reconciliation and marker cleanup change color and tags without deriving
    // is_saved, so derive it once for every row.
    if let Err(error) = table
        .update()
        .column("is_saved", filter::IS_SAVED_SQL)
        .execute()
        .await
    {
        report
            .errors
            .push(format!("cache Saved state: {error}; rerun library upgrade"));
    }
    if report.errors.is_empty() {
        if let Err(error) = registry.write_upgrade(dir, lock).await {
            report.errors.push(format!("tag definitions: {error}"));
        }
        for column in ["color", "kind"] {
            if let Err(error) = table
                .create_index(&[column], lancedb::index::Index::Bitmap(Default::default()))
                .execute()
                .await
            {
                report
                    .errors
                    .push(format!("{column} index: {error}; rerun library upgrade"));
            }
        }
    }
    if report.errors.is_empty() {
        if let Err(error) = async {
            checkpoint(dir, "cache_finalize")?;
            maintain_cache(&db, &table).await
        }
        .await
        {
            report
                .errors
                .push(format!("cache maintenance: {error}; rerun library upgrade"));
        }
    }
    if should_migrate_topic_tags(source_version, target) && report.errors.is_empty() {
        migrate_topic_tags(dir, lock, &mut report).await;
    }
    migrate_resource_references(dir, lock, source_version, target, &mut report).await;
    retire_smart_folder_criteria(dir, lock, source_version, target, &mut report).await;
    rename_favorites_store(dir, lock, target, &mut report).await;
    user_text::escape(dir, lock, source_version, target, &mut report, &progress).await;
    feed_html::sanitize(
        location,
        lock,
        source_version,
        target,
        sanitize,
        &mut report,
        &progress,
    )
    .await;
    progress(UpgradeProgress::from_report(
        UpgradePhase::Finishing,
        &report,
    ));
    if report.errors.is_empty() {
        if let Err(error) = complete_upgrade(dir, target, upgrade) {
            report
                .errors
                .push(format!("complete library upgrade: {error}"));
        }
    }
    report
}

/// The version that saves what the user types escaped, and Feed data sanitized.
fn escapes_user_text(
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
) -> bool {
    let version = library::LibraryVersion::new(0, 37);
    source.is_none_or(|source| source < version) && target >= version
}

/// The files with this extension in a folder that may not exist.
fn files(
    folder: &Path,
    extension: &'static str,
) -> std::io::Result<impl Iterator<Item = std::io::Result<std::path::PathBuf>>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        entries => Some(entries?),
    };
    let paths = entries
        .into_iter()
        .flatten()
        .map(|entry| entry.map(|entry| entry.path()));
    Ok(paths.filter(move |path| {
        path.as_ref().map_or(true, |path| {
            path.extension().is_some_and(|own| own == extension)
        })
    }))
}

fn should_migrate_topic_tags(
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
) -> bool {
    let version = library::LibraryVersion::new(0, 26);
    source.is_none_or(|source| source < version) && target >= version
}

async fn migrate_topic_tags(dir: &Path, lock: &FileLock, report: &mut UpgradeReport) {
    if let Err(error) = topic_tags::migrate(dir, lock, report).await {
        report
            .errors
            .push(format!("Topic tags: {error}; rerun library upgrade"));
    }
}

async fn maintain_cache(db: &EmbeddingsDb, table: &lancedb::Table) -> Result<(), Error> {
    db.maintain().await?;
    // The converter's direct table handle must follow versions pruned by core.
    table.checkout_latest().await?;
    Ok(())
}

async fn reconcile_report(
    table: &lancedb::Table,
    states: &mut Vec<EntryState>,
    registry: &mut crate::tags::Tags,
    dir: &Path,
    lock: &FileLock,
    report: &mut UpgradeReport,
) {
    if states.is_empty() {
        return;
    }
    let mut resolver = registry.resolver();
    for (.., names) in states.iter() {
        if resolver.resolve(names).is_err() {
            if let Err(error) = registry.discover(names) {
                report
                    .errors
                    .push(format!("tag discovery: {error}; rerun library upgrade"));
                states.clear();
                return;
            }
            resolver = registry.resolver();
        }
    }
    if let Err(error) = registry.write_upgrade(dir, lock).await {
        report
            .errors
            .push(format!("tag definitions: {error}; rerun library upgrade"));
        states.clear();
        return;
    }
    match async {
        checkpoint(dir, "cache_reconcile")?;
        reconcile(table, states, registry, lock).await
    }
    .await
    {
        Ok(count) => report.reconciled += count,
        Err(error) => report.errors.push(format!(
            "cache reconciliation for batch starting with {}: {error}; rerun library upgrade",
            states[0].0
        )),
    }
    states.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        persistence::articles::read_article,
        types::{Entry, ListEntity},
    };

    fn values(raw: &str) -> BTreeMap<String, Value> {
        let yaml = raw
            .trim_start()
            .strip_prefix("---\n")
            .unwrap()
            .split_once("\n---\n")
            .unwrap()
            .0;
        noyalib::from_str(yaml).unwrap()
    }

    fn document(fields: &str) -> String {
        format!(
            "---\nsource: https://example.org/a\ntitle: Saved\ncreated: yesterday\nupdated: then\ncustom: {{nested: [one, two]}}\nannotations:\n  - id: note\n    text: [selection]\n    occurrence: [0]\n    color: yellow\n    comment: Irreplaceable\n    created_at: then\n{fields}\n---\n\nBody\n\n"
        )
    }

    fn seed(dir: &Path, id: &str, fields: &str) -> std::path::PathBuf {
        let path = library::entry_path(dir, id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, document(fields)).unwrap();
        path
    }

    async fn table(dir: &Path, lock: &FileLock) -> lancedb::Table {
        EmbeddingsDb::open_writer(&LibraryLocation::local(dir), lock)
            .await
            .unwrap();
        lancedb::connect(
            library::index_path(&LibraryLocation::local(dir))
                .to_str()
                .unwrap(),
        )
        .execute()
        .await
        .unwrap()
        .open_table("documents")
        .execute()
        .await
        .unwrap()
    }

    #[test]
    fn bookmark_conversion_preserves_palette_colors_and_retries() {
        for color in ["red", "orange", "yellow", "green", "blue", "violet"] {
            let original = document(&format!("color: {color}\ntags: [research, bookmark]"));
            let conversion = convert(&original).unwrap();
            assert_eq!(conversion.color.as_deref(), Some(color));
            let rendered = conversion.rendered.unwrap();
            assert!(rendered.ends_with("---\n\nBody\n\n"));
            assert_eq!(values(&rendered)["custom"], values(&original)["custom"]);
            assert_eq!(
                values(&rendered)["tags"],
                noyalib::to_value(&["research"]).unwrap()
            );
            assert!(convert(&rendered).unwrap().rendered.is_none());
        }
        let unmarked = convert(&document("tags: [research]")).unwrap();
        assert!(unmarked.color.is_none());
        assert!(unmarked.rendered.is_none());
        assert!(convert(&document("color: invalid\ntags: [bookmark]")).is_err());
    }

    #[test]
    fn conversion_preserves_state_metadata_and_exact_body_and_is_idempotent() {
        for (fields, unread, changed) in [
            ("tags: [research, unread, bookmark]", true, true),
            ("tags: [research, bookmark]", false, true),
            (
                "is_unread: true\ntags: [research, unread, bookmark]",
                true,
                true,
            ),
            (
                "is_unread: false\ntags: [research, unread, bookmark]",
                false,
                true,
            ),
            ("is_unread: true\ntags: [research, bookmark]", true, true),
            ("is_unread: false\ntags: [research, bookmark]", false, true),
        ] {
            let original = document(fields);
            let converted = convert(&original).unwrap();
            assert_eq!(converted.is_unread, unread);
            assert_eq!(converted.rendered.is_some(), changed);
            let saved = converted.rendered.as_deref().unwrap_or(&original);
            let mut expected = values(&original);
            expected.insert("tags".into(), noyalib::to_value(&vec!["research"]).unwrap());
            expected.insert("color".into(), Value::String("blue".into()));
            if unread {
                expected.insert("is_unread".into(), Value::Bool(true));
            } else {
                expected.remove("is_unread");
            }
            assert_eq!(values(saved), expected);
            assert!(saved.ends_with("---\n\nBody\n\n"));
            assert!(convert(saved).unwrap().rendered.is_none());
        }
        let absent = document("custom_state: retained");
        assert!(convert(&absent).unwrap().rendered.is_none());
        let false_without_tags = convert(&document("is_unread: false"))
            .unwrap()
            .rendered
            .unwrap();
        assert!(!values(&false_without_tags).contains_key("tags"));
        assert!(!values(&false_without_tags).contains_key("is_unread"));
        let unsupported = document("tags: [unread]\nimages: {old: unsupported}");
        assert!(!values(&convert(&unsupported).unwrap().rendered.unwrap()).contains_key("images"));
    }

    #[tokio::test]
    async fn upgrade_records_which_articles_have_a_comment() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
        fs::create_dir_all(root.join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(root, library::LibraryVersion::new(0, 33), &lock)
            .unwrap()
            .unwrap()
            .complete()
            .unwrap();
        let write = |root: &Path, id: &str, raw: &str| {
            let path = library::entry_path(root, id);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, raw).unwrap();
            path
        };
        let raw = |id: &str, note: &str| {
            format!(
                "---\nsource: https://example.org/{id}\ntitle: T\ncreated: 2026-01-01T00:00:00Z\n{note}---\n"
            )
        };
        let commented = write(root, "commented", &raw("commented", "note: Mine # kept\n"));
        write(root, "plain", &raw("plain", ""));
        let trash = library::trash_dir(root);
        write(&trash, "trashed", &raw("trashed", "note: Mine\n"));
        write(root, "broken", "not an article");

        let db = EmbeddingsDb::open(&LibraryLocation::local(root))
            .await
            .unwrap();
        let mut rows = Vec::new();
        for id in ["commented", "plain", "trashed"] {
            let entry = crate::md::md_to_entry(crate::md::Markdown {
                id: id.into(),
                fm: crate::md::parse_frontmatter(&raw(id, "")).unwrap(),
                body: String::new(),
            });
            let vector = Some(vec![0.5; 384]);
            rows.push(crate::embeddings::db::EmbeddingEntry::from_entry(
                &entry,
                "",
                vector,
                vec![],
            ));
        }
        db.create_batch(rows).await.unwrap();
        db.drop_column("has_comment").await;
        drop(db);

        let report = run_upgrade(root, &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(root))
            .await
            .unwrap();
        let recorded = db.commented_ids().await.unwrap();
        assert_eq!(
            recorded,
            std::collections::HashSet::from(["commented", "trashed"].map(String::from))
        );
        assert!(db.saved_ids().await.unwrap().contains("commented"));
        assert!(!db.saved_ids().await.unwrap().contains("plain"));
        let row = db.find_entry_by_id("commented").await.unwrap().unwrap();
        assert!(row.vector.is_some());
        assert_eq!(
            fs::read_to_string(commented).unwrap(),
            raw("commented", "comment: Mine # kept\n")
        );
    }

    #[tokio::test]
    async fn article_comment_upgrade_keeps_existing_entry_bytes_without_inventing_comments() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 19),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let path = library::entry_path(dir.path(), "saved");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let raw = "---\nid: saved\nsource: https://example.com/saved\ncolor: blue\ncustom: retained # comment\n---\n\nExact **body**\n\n";
        fs::write(&path, raw).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        assert_eq!(
            crate::persistence::articles::read_article(dir.path(), "saved")
                .await
                .unwrap()
                .comment,
            None
        );
        assert!(
            library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
    }

    fn library_at(version: library::LibraryVersion) -> (tempfile::TempDir, FileLock) {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(dir.path(), version, &lock)
            .unwrap()
            .unwrap()
            .complete()
            .unwrap();
        (dir, lock)
    }

    const OLD_FAVORITES: &str = "pins:\n- type: topic\n  id: topic\n- type: group\n  id: outer\n  title: Outer\n  children:\n  - type: site\n    hostname: example.com\n  - type: group\n    id: inner\n    title: Inner\n    children:\n    - type: entry\n      id: article\n- type: feed\n  id: feed\n";

    #[tokio::test]
    async fn upgrade_renames_the_favorites_store_and_keeps_folders_targets_and_order() {
        use crate::favorites::Favorites;
        let (dir, lock) = library_at(library::LibraryVersion::new(0, 32));
        let old = library::legacy_favorites_path(dir.path());
        let new = library::favorites_path(dir.path());
        fs::write(&old, OLD_FAVORITES).unwrap();
        // A library that is not upgraded yet still shows its favorites.
        let before = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(before.targets().len(), 4);

        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert!(!old.exists());
        assert!(fs::read_to_string(&new).unwrap().starts_with("favorites:"));
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), before);
    }

    #[tokio::test]
    async fn an_interrupted_favorites_rename_resumes_from_the_complete_new_store() {
        use crate::favorites::Favorites;
        let (dir, lock) = library_at(library::LibraryVersion::new(0, 32));
        let old = library::legacy_favorites_path(dir.path());
        fs::write(&old, OLD_FAVORITES).unwrap();
        let expected = Favorites::read(dir.path()).await.unwrap();
        // Stopped after the new store was written and before the old one was deleted.
        drop(
            library::LibraryManifest::begin_upgrade(dir.path(), application_version(), &lock)
                .unwrap(),
        );
        fs::write(
            library::favorites_path(dir.path()),
            expected.serialize().unwrap(),
        )
        .unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert!(!old.exists());
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), expected);
    }

    #[tokio::test]
    async fn upgrade_without_a_favorites_store_creates_none() {
        let (dir, lock) = library_at(library::LibraryVersion::new(0, 32));
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert!(!library::favorites_path(dir.path()).exists());
    }

    #[tokio::test]
    async fn an_unreadable_old_favorites_store_is_kept_and_the_upgrade_stays_pending() {
        let (dir, lock) = library_at(library::LibraryVersion::new(0, 32));
        let old = library::legacy_favorites_path(dir.path());
        fs::write(&old, "pins: [{type: entry, id: ../bad}]").unwrap();
        assert!(!run_upgrade(dir.path(), &lock).await.errors.is_empty());
        assert!(old.exists());
        assert!(!library::favorites_path(dir.path()).exists());
        fs::write(&old, OLD_FAVORITES).unwrap();
        assert!(run_upgrade(dir.path(), &lock).await.errors.is_empty());
        assert!(!old.exists());
    }

    #[tokio::test]
    async fn nested_favorite_upgrade_preserves_flat_bytes_and_resumes_pending_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 14),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let raw = "# retained comment\nfavorites: [{type: entry, id: absent}, {type: site, hostname: example.com}]\n";
        fs::write(library::favorites_path(dir.path()), raw).unwrap();
        // Interrupt after announcing the target, before metadata completion.
        drop(
            library::LibraryManifest::begin_upgrade(dir.path(), application_version(), &lock)
                .unwrap(),
        );
        for _ in 0..2 {
            let report = run_upgrade(dir.path(), &lock).await;
            assert!(report.errors.is_empty(), "{report:?}");
            assert_eq!(
                fs::read_to_string(library::favorites_path(dir.path())).unwrap(),
                raw
            );
            assert!(!library::index_path(&LibraryLocation::local(dir.path())).exists());
        }
        assert!(
            library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
    }

    #[tokio::test]
    async fn nested_favorite_upgrade_keeps_invalid_store_pending_and_can_retry() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 14),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let raw = "favorites: [{type: group, id: bad, title: '', children: []}]";
        fs::write(library::favorites_path(dir.path()), raw).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(!report.errors.is_empty());
        assert_eq!(
            fs::read_to_string(library::favorites_path(dir.path())).unwrap(),
            raw
        );
        assert!(
            !library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
        fs::write(library::favorites_path(dir.path()), "favorites: []\n").unwrap();
        assert!(run_upgrade(dir.path(), &lock).await.errors.is_empty());
    }

    #[tokio::test]
    async fn upgrade_preserves_site_favorites_without_creating_site_cache_rows() {
        use crate::favorites::{FavoriteTarget, Favorites};
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let favorites = Favorites {
            favorites: vec![
                FavoriteTarget::Site {
                    hostname: "example.com".into(),
                }
                .into(),
            ],
        };
        fs::write(
            library::favorites_path(dir.path()),
            favorites.serialize().unwrap(),
        )
        .unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), favorites);
        assert_eq!(
            table(dir.path(), &lock)
                .await
                .count_rows(None)
                .await
                .unwrap(),
            0
        );
    }

    #[test]
    fn block_tag_migrations_preserve_siblings_body_and_retry_safely() {
        let preserved = "# Keep this sibling comment\ncustom: {id: 29688640e516, ratio: 1.234567890123456789}\nfavicon: ../images/abcdef123456/112233445566\n";
        for indent in ["", "  "] {
            for tags in [
                vec!["bookmark"],
                vec!["pinned", "unread", "bookmark", "research"],
            ] {
                let sequence: String = tags
                    .iter()
                    .map(|tag| format!("{indent}- {tag}\n"))
                    .collect();
                for suffix in ["", preserved] {
                    let original =
                        format!("---\ntitle: Saved\ntags:\n{sequence}{suffix}---\n\nBody\r\n\n");
                    let pinned = convert_markdown_pin(&original).unwrap();
                    let after_pin = pinned.as_deref().unwrap_or(&original);
                    let converted = convert(after_pin).unwrap();
                    assert_eq!(converted.color.as_deref(), Some("blue"));
                    let saved = converted.rendered.unwrap();
                    assert!(saved.contains(suffix), "sibling changed: {saved}");
                    assert!(saved.ends_with("---\n\nBody\r\n\n"));
                    let expected: Vec<_> = tags
                        .iter()
                        .copied()
                        .filter(|tag| *tag == "research")
                        .collect();
                    assert_eq!(
                        values(&saved)["tags"],
                        noyalib::to_value(&expected).unwrap()
                    );
                    assert_eq!(converted.is_unread, tags.contains(&"unread"));
                    assert!(convert_markdown_pin(&saved).unwrap().is_none());
                    assert!(convert(&saved).unwrap().rendered.is_none());
                }
            }
        }
    }

    #[test]
    fn multiline_and_flow_metadata_removal_preserves_other_fields() {
        let cases = [
            "title: Saved\ntags:\n- unread\n- bookmark\n- research\nis_unread:\n  false\nimages:\n  one:\n    nested: unsupported\n# Keep sibling\ncustom: {id: 29688640e516}\n",
            "{images: {one: {nested: unsupported}}, tags: [unread, bookmark, research], is_unread: false, custom: {id: 29688640e516}}\n",
            "{tags: [unread, bookmark, research], is_unread: false, custom: {id: 29688640e516}, images: {one: {nested: unsupported}}}\n",
        ];
        for fields in cases {
            let raw = format!("---\n{fields}---\n\nExact body\r\n");
            let converted = convert(&raw).unwrap();
            let saved = converted.rendered.unwrap();
            assert!(!converted.is_unread);
            let result = values(&saved);
            assert!(!result.contains_key("images"));
            assert!(!result.contains_key("is_unread"));
            assert_eq!(result["tags"], noyalib::to_value(&["research"]).unwrap());
            assert_eq!(result["color"], Value::String("blue".into()));
            assert!(saved.contains("custom: {id: 29688640e516}"));
            assert!(saved.ends_with("---\n\nExact body\r\n"));
            if fields.contains("# Keep sibling") {
                assert!(saved.contains("# Keep sibling\n"));
            }
            assert!(convert(&saved).unwrap().rendered.is_none());
        }
    }

    #[test]
    fn migrations_preserve_numeric_looking_ids_and_unrelated_scalar_bytes() {
        // Real damaged reference, plus finite exponent and leading-zero IDs.
        // Compare source bytes: generic Value comparisons would already have
        // lost the original lexical ID before checking the output.
        let unrelated = r#"items:
  - type: annotation
    id: '62eeae91-660b-40d8-8980-1d447491796e'
    reference: 29688640e516
  - type: entry
    id: 12345678e001
  - type: entry
    id: 000123456789
custom:
  quoted_id: "29688640e516"
  ratio: 1.234567890123456789
  flag: true
  note: |-
    Keep this text exactly.
"#;
        for tags in [
            "[pinned, research]",
            "[unread, research]",
            "[pinned, unread, research]",
        ] {
            let raw =
                format!("---\ntitle: Example\ntags: {tags}\n{unrelated}---\n\nExact body\r\n");
            let pinned = convert_markdown_pin(&raw).unwrap();
            let after_pin = pinned.as_deref().unwrap_or(&raw);
            let reading = convert(after_pin).unwrap();
            let saved = reading.rendered.as_deref().unwrap_or(after_pin);
            assert!(
                saved.contains(unrelated),
                "unrelated fields changed: {saved}"
            );
            assert!(saved.ends_with("---\n\nExact body\r\n"));
            assert!(!saved.contains(".inf"));
            assert!(convert_markdown_pin(saved).unwrap().is_none());
            assert!(convert(saved).unwrap().rendered.is_none());
        }
    }

    #[tokio::test]
    async fn favorite_conversion_retries_preserve_transferred_and_unresolved_references() {
        use crate::favorites::{FavoriteTarget, Favorites};
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let article = seed(
            dir.path(),
            "article",
            "tags: [pinned, research, bookmark]\nis_unread: true",
        );
        let topic = library::topic_path(dir.path(), "topic");
        fs::create_dir_all(topic.parent().unwrap()).unwrap();
        fs::write(&topic, document("tags: [pinned, research]")).unwrap();
        let feed = library::feed_path(dir.path(), "feed");
        fs::create_dir_all(feed.parent().unwrap()).unwrap();
        fs::write(&feed, r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>Kept title</title><updated>2026-01-01T00:00:00Z</updated><category term="pinned" scheme="https://xaga.app/ns/tag"/><category term="pinned"/><entry><id>entry</id><title>Kept entry</title><updated>2026-01-01T00:00:00Z</updated></entry></feed>"#).unwrap();
        // Simulates interruption after central membership committed but before marker removal.
        let initial = Favorites {
            favorites: vec![
                FavoriteTarget::Entry {
                    id: "unresolved".into(),
                }
                .into(),
                FavoriteTarget::Entry {
                    id: "article".into(),
                }
                .into(),
            ],
        };
        write_atomic(
            &library::favorites_path(dir.path()),
            &noyalib::to_string(&initial).unwrap(),
            &lock,
        )
        .unwrap();
        convert_pins(dir.path(), &lock).await.unwrap();
        let favorites = Favorites::read(dir.path()).await.unwrap();
        assert_eq!(
            favorites.targets(),
            vec![
                FavoriteTarget::Entry {
                    id: "unresolved".into()
                },
                FavoriteTarget::Entry {
                    id: "article".into()
                },
                FavoriteTarget::Topic { id: "topic".into() },
                FavoriteTarget::Feed { id: "feed".into() }
            ]
        );
        let saved = fs::read_to_string(&article).unwrap();
        assert_eq!(
            values(&saved)["tags"],
            noyalib::to_value(&vec!["research", "bookmark"]).unwrap()
        );
        assert!(saved.ends_with("---\n\nBody\n\n"));
        assert_eq!(
            values(&saved)["annotations"],
            values(&document(""))["annotations"]
        );
        let atom = crate::atom::parse_atom(&fs::read_to_string(&feed).unwrap()).unwrap();
        assert_eq!(atom.title().value, "Kept title");
        assert_eq!(atom.entries().len(), 1);
        assert_eq!(atom.categories().len(), 1); // Publisher category survives.
        let before = [article, topic, feed].map(|path| fs::read(path).unwrap());
        convert_pins(dir.path(), &lock).await.unwrap();
        assert_eq!(Favorites::read(dir.path()).await.unwrap(), favorites);
        assert_eq!(
            before,
            [
                library::entry_path(dir.path(), "article"),
                library::topic_path(dir.path(), "topic"),
                library::feed_path(dir.path(), "feed")
            ]
            .map(|path| fs::read(path).unwrap())
        );
    }

    #[tokio::test]
    async fn favorite_conversion_reads_large_atom_and_preserves_feed_data() {
        use crate::favorites::{FavoriteTarget, Favorites};
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let path = library::feed_path(dir.path(), "large");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let content = "a".repeat(MAX_MD_BYTES as usize + 1024);
        let raw = format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>large</id><title>Large feed</title><updated>2026-01-01T00:00:00Z</updated><link rel="self" href="https://example.org/feed"/><category term="pinned" scheme="https://xaga.app/ns/tag"/><category term="pinned"/><entry><id>entry</id><title>Kept title</title><updated>2026-01-01T00:00:00Z</updated><content type="text">{content}</content></entry></feed>"#
        );
        assert!(raw.len() as u64 > MAX_MD_BYTES);
        fs::write(&path, &raw).unwrap();
        let mut expected = crate::atom::parse_atom(&raw).unwrap();
        expected.categories.remove(0); // Only the app-local marker is removed.
        crate::atom::ensure_local_id(&mut expected, &path).unwrap();
        convert_pins(dir.path(), &lock).await.unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        let actual = crate::atom::parse_atom(&saved).unwrap();
        assert!(
            actual == expected,
            "feed metadata, entries and content must survive conversion"
        );
        assert!(
            Favorites::read(dir.path())
                .await
                .unwrap()
                .contains(&FavoriteTarget::Feed { id: "large".into() })
        );
        convert_pins(dir.path(), &lock).await.unwrap();
        assert!(
            fs::read_to_string(&path).unwrap() == saved,
            "retry must not rewrite the converted feed"
        );
    }

    #[tokio::test]
    async fn favorite_conversion_keeps_markdown_limit_and_reports_the_source_path() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let path = seed(dir.path(), "oversized", "tags: [pinned]");
        let mut raw = fs::read_to_string(&path).unwrap();
        raw.push_str(&"a".repeat(MAX_MD_BYTES as usize));
        fs::write(&path, &raw).unwrap();
        let error = convert_pins(dir.path(), &lock)
            .await
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert!(error.contains(path.to_str().unwrap()), "{error}");
        assert!(error.contains("12 MiB"), "{error}");
        assert!(
            fs::read_to_string(&path).unwrap() == raw,
            "failed conversion must preserve the file"
        );
        assert!(!library::favorites_path(dir.path()).exists());
    }

    #[tokio::test]
    async fn favorite_conversion_parse_errors_report_the_source_path() {
        for (record_path, raw) in [
            (
                library::feed_path as fn(&Path, &str) -> std::path::PathBuf,
                "<feed><broken",
            ),
            (library::entry_path, "missing frontmatter"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
            fs::create_dir_all(dir.path().join("metadata")).unwrap();
            let path = record_path(dir.path(), "bad");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, raw).unwrap();
            let error = convert_pins(dir.path(), &lock)
                .await
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            assert!(error.contains(path.to_str().unwrap()), "{error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        }
    }

    #[test]
    fn malformed_files_and_anchors_are_refused() {
        for raw in [
            "body",
            "---\ntags: [unfinished\n---\nbody",
            "---\ncustom: &secret [a]\nother: *secret\n---\nBody",
            "---\nis_unread: invalid\n---\nBody",
            "---\ntags: not-a-list\n---\nBody",
        ] {
            assert!(convert(raw).is_err(), "{raw}");
        }
    }

    #[tokio::test]
    async fn retry_repairs_existing_cache_preserves_other_columns_and_leaves_files_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let path = seed(
            dir.path(),
            "entry",
            "is_unread: true\ncolor: blue\ntags: [research, pinned]",
        );
        let original = fs::read_to_string(&path).unwrap();
        let article = read_article(dir.path(), "entry").await.unwrap();
        let mut registry = crate::tags::Tags::default();
        registry
            .discover(article.meta.tags.as_deref().unwrap_or_default())
            .unwrap();
        registry.write_upgrade(dir.path(), &lock).await.unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
            .await
            .unwrap();
        let (tx, _) = flume::unbounded::<Entry>();
        let (annotation_tx, _) = flume::unbounded::<ListEntity>();
        crate::embeddings::reconcile_entry(
            &article,
            &db,
            &flume::unbounded().0,
            &tx,
            &annotation_tx,
        )
        .await
        .unwrap();
        seed(dir.path(), "read-entry", "color: blue\ncomment: Mine");
        let mut read_article = read_article(dir.path(), "read-entry").await.unwrap();
        read_article.annotations.clear();
        crate::embeddings::reconcile_entry(
            &read_article,
            &db,
            &flume::unbounded().0,
            &tx,
            &annotation_tx,
        )
        .await
        .unwrap();
        let table = table(dir.path(), &lock).await;
        table
            .add_columns(
                lancedb::table::NewColumnTransform::SqlExpressions(vec![(
                    "is_bookmarked".into(),
                    "true".into(),
                )]),
                None,
            )
            .await
            .unwrap();
        table
            .create_index(
                &["is_bookmarked"],
                lancedb::index::Index::Bitmap(Default::default()),
            )
            .execute()
            .await
            .unwrap();

        table
            .update()
            .only_if("id = 'read-entry'")
            .column("is_unread", "true")
            .column("tags", "['unread', 'bookmark']")
            .execute()
            .await
            .unwrap();
        table
            .update()
            .only_if("id = 'entry'")
            .column("is_unread", "false")
            .column("tags", "['research', 'unread', 'bookmark', 'pinned']")
            .column("topics", "['topic']")
            .column(
                "vector",
                format!(
                    "arrow_cast([{}], 'FixedSizeList(384, Float32)')",
                    vec!["0.1"; 384].join(",")
                ),
            )
            .execute()
            .await
            .unwrap();
        // These direct writes bypass derivation; make every row's is_saved stale.
        table
            .update()
            .column("is_saved", "NOT coalesce(is_saved, false)")
            .execute()
            .await
            .unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(report.converted, 0);
        assert_eq!(report.unchanged, 2);
        assert_eq!(report.reconciled, 2);
        assert_eq!(
            values(&fs::read_to_string(&path).unwrap())["custom"],
            values(&original)["custom"]
        );
        let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        // Refresh this independently opened handle after CLI schema conversion.
        table.checkout_latest().await.unwrap();
        assert!(
            table
                .schema()
                .await
                .unwrap()
                .field_with_name("is_bookmarked")
                .is_err()
        );
        // Conversion changes color and tags in place; is_saved follows them.
        let derived = filter::saved_derived(None);
        let count = |matching: filter::Filter| rows::count(&table, Some(matching));
        let saved = count(derived.clone()).await.unwrap();
        assert_eq!(count(filter::is_saved_column()).await.unwrap(), saved);
        assert_eq!(
            count(filter::is_saved_column().and(derived)).await.unwrap(),
            saved
        );
        assert!(
            table
                .list_indices()
                .await
                .unwrap()
                .iter()
                .all(|index| !index.columns.iter().any(|column| column == "is_bookmarked"))
        );
        let row = db.find_entry_by_id("entry").await.unwrap().unwrap();
        let read_row = db.find_entry_by_id("read-entry").await.unwrap().unwrap();
        assert!(!read_row.is_unread && !read_row.color.is_empty() && read_row.has_comment);
        assert!(read_row.tags.is_empty());
        assert!(row.is_unread && !row.color.is_empty() && row.is_favorite);
        assert_eq!(
            row.tags,
            crate::tags::Tags::read(dir.path())
                .await
                .unwrap()
                .resolver()
                .resolve(&["research".into()])
                .unwrap()
        );
        assert_eq!(db.filter_favorite_entries().await.unwrap()[0].id, "entry");
        assert_eq!(row.topics, vec!["topic"]);
        assert_eq!(row.entities, vec!["note"]);
        assert_eq!(row.vector, Some(vec![0.1; 384]));
        let annotation = db.find_entry_by_id("note").await.unwrap().unwrap();
        assert_eq!(annotation.title, "selection");
        assert_eq!(annotation.reference, "entry");
        assert_eq!(annotation.color, "yellow");
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(report.reconciled, 0);
        let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(manifest.format_version(), Some(application_version()));
        assert_eq!(manifest.migration_target(), None);
    }

    #[tokio::test]
    async fn interrupted_checkpoints_preserve_source_and_memberships_on_newer_retry() {
        for phase in [
            "before_replace",
            "after_replace",
            "pins_committed",
            "source_converted",
            "cache_open",
            "cache_reconcile",
            "cache_finalize",
            "manifest_complete",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = seed(
                dir.path(),
                "000000000000",
                "tags: [pinned, unread, bookmark, Research]",
            );
            let original = fs::read_to_string(&path).unwrap();
            let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
            fs::create_dir_all(dir.path().join("metadata")).unwrap();
            // Include a real cache row: reconciliation must repair it on retry,
            // preserving columns owned by other parts of the application.
            let cache = table(dir.path(), &lock).await;
            seed_cache_rows(&cache, 0, 1).await;
            let before_row = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
                .await
                .unwrap()
                .find_entry_by_id("000000000000")
                .await
                .unwrap()
                .unwrap();
            let key = if matches!(
                phase,
                "before_replace" | "after_replace" | "pins_committed" | "source_converted"
            ) {
                path.clone()
            } else {
                dir.path().to_owned()
            };
            faults().lock().unwrap().insert((key, phase.into()));
            let report = upgrade_library(
                &LibraryLocation::local(dir.path()),
                &lock,
                library::LibraryVersion::new(0, 16),
                &async |html| Ok(html),
                |_| {},
            )
            .await;
            assert!(!report.errors.is_empty(), "{phase}: {report:?}");
            let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
            assert_eq!(manifest.format_version(), None, "{phase}");
            assert_eq!(
                manifest.migration_target(),
                Some(library::LibraryVersion::new(0, 16)),
                "{phase}"
            );
            let interrupted = fs::read_to_string(&path).unwrap();
            // Every exposed source is a complete, parseable document with the
            // exact body and annotation payload preserved.
            let fields = values(&interrupted);
            assert_eq!(
                fields.get("annotations"),
                values(&original).get("annotations"),
                "{phase}"
            );
            assert_eq!(
                interrupted.split_once("\n---\n").unwrap().1,
                original.split_once("\n---\n").unwrap().1,
                "{phase}"
            );
            if phase == "cache_open" {
                assert_eq!(interrupted, original);
            }
            let retry = upgrade_library(
                &LibraryLocation::local(dir.path()),
                &lock,
                library::LibraryVersion::new(0, 17),
                &async |html| Ok(html),
                |_| {},
            )
            .await;
            assert!(retry.errors.is_empty(), "{phase}: {retry:?}");
            let final_source = fs::read_to_string(&path).unwrap();
            let fields = values(&final_source);
            assert_eq!(fields.get("is_unread"), Some(&Value::Bool(true)), "{phase}");
            assert_eq!(
                fields.get("color"),
                Some(&Value::String("blue".into())),
                "{phase}"
            );
            let favorites = crate::favorites::Favorites::read(dir.path()).await.unwrap();
            assert_eq!(
                favorites.targets(),
                vec![crate::favorites::FavoriteTarget::Entry {
                    id: "000000000000".into()
                }],
                "{phase}"
            );
            assert!(
                library::LibraryManifest::read(dir.path())
                    .unwrap()
                    .unwrap()
                    .matches_version(library::LibraryVersion::new(0, 17))
            );
            let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
                .await
                .unwrap();
            let row = db.find_entry_by_id("000000000000").await.unwrap().unwrap();
            assert!(row.is_unread);
            assert_eq!(row.color, "blue");
            assert_eq!(row.title, before_row.title);
            assert_eq!(row.topics, before_row.topics);
            assert_eq!(row.entities, before_row.entities);
            assert_eq!(row.vector, before_row.vector);
            let again = upgrade_library(
                &LibraryLocation::local(dir.path()),
                &lock,
                library::LibraryVersion::new(0, 17),
                &async |html| Ok(html),
                |_| {},
            )
            .await;
            assert!(again.errors.is_empty());
            assert_eq!(fs::read_to_string(&path).unwrap(), final_source);
        }
    }

    #[tokio::test]
    async fn unreadable_source_does_not_prevent_independent_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let good = seed(dir.path(), "good", "tags: [pinned, unread]");
        // A directory with a source extension deterministically exercises the
        // unreadable-file path even under elevated test runners.
        let bad = library::entry_path(dir.path(), "unreadable");
        fs::create_dir(&bad).unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(!report.errors.is_empty());
        assert!(bad.is_dir());
        assert_eq!(
            values(&fs::read_to_string(&good).unwrap()).get("is_unread"),
            Some(&Value::Bool(true))
        );
        assert!(
            library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .migration_target()
                .is_some()
        );
        fs::remove_dir(&bad).unwrap();
        let retry = run_upgrade(dir.path(), &lock).await;
        assert!(retry.errors.is_empty(), "{retry:?}");
    }

    #[tokio::test]
    async fn bad_favorite_source_does_not_block_independent_files_and_store_retry_is_safe() {
        let dir = tempfile::tempdir().unwrap();
        let bad = seed(dir.path(), "bad", "tags: [unfinished");
        let before = fs::read_to_string(&bad).unwrap();
        let good = seed(dir.path(), "good", "tags: [pinned, unread]");
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(!report.errors.is_empty());
        assert_eq!(fs::read_to_string(&bad).unwrap(), before);
        assert_eq!(
            values(&fs::read_to_string(&good).unwrap()).get("is_unread"),
            Some(&Value::Bool(true))
        );
        assert!(
            crate::favorites::Favorites::read(dir.path())
                .await
                .unwrap()
                .contains(&crate::favorites::FavoriteTarget::Entry { id: "good".into() })
        );
        seed(dir.path(), "bad", "tags: [pinned, unread]");
        let retry = run_upgrade(dir.path(), &lock).await;
        assert!(retry.errors.is_empty(), "{retry:?}");
        assert_eq!(
            crate::favorites::Favorites::read(dir.path())
                .await
                .unwrap()
                .targets()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn conversion_reports_errors_retries_and_keeps_libraries_isolated() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let good = seed(first.path(), "good", "tags: [research, unread]");
        let bad = seed(first.path(), "bad", "is_unread: invalid");
        let other = seed(second.path(), "good", "tags: [research, unread]");
        let other_before = fs::read_to_string(&other).unwrap();
        let bad_before = fs::read_to_string(&bad).unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(first.path())).unwrap();
        assert!(library::acquire_lock(&LibraryLocation::local(first.path())).is_none());
        let report = run_upgrade(first.path(), &lock).await;
        assert_eq!(report.converted, 1);
        assert_eq!(report.errors.len(), 1, "{report:?}");
        assert!(
            library::LibraryManifest::read(first.path())
                .unwrap()
                .unwrap()
                .migration_target()
                .is_some()
        );

        assert!(report.errors[0].contains("bad.md"));
        assert_eq!(fs::read_to_string(&bad).unwrap(), bad_before);
        assert_eq!(fs::read_to_string(&other).unwrap(), other_before);
        assert!(
            values(&fs::read_to_string(&good).unwrap()).get("is_unread")
                == Some(&Value::Bool(true))
        );
        seed(first.path(), "bad", "tags: [unread]");
        let report = run_upgrade(first.path(), &lock).await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(report.converted, 1);
        assert_eq!(report.unchanged, 1);
        assert!(
            library::LibraryManifest::read(first.path())
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
    }

    #[tokio::test]
    async fn failed_cache_open_is_an_error_and_leaves_source_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = seed(dir.path(), "entry", "tags: [unread]");
        let original = fs::read_to_string(&path).unwrap();
        fs::create_dir_all(
            library::index_path(&LibraryLocation::local(dir.path()))
                .parent()
                .unwrap(),
        )
        .unwrap();
        fs::write(
            library::index_path(&LibraryLocation::local(dir.path())),
            "not a database directory",
        )
        .unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(!report.errors.is_empty());
        assert!(report.errors[0].contains("cache"));
        let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(manifest.format_version(), None);
        assert_eq!(manifest.migration_target(), Some(application_version()));

        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    #[tokio::test]
    async fn tag_upgrade_013_preserves_labels_and_retries_without_rekeying() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 13),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let path = seed(
            dir.path(),
            "entry",
            "tags: [Research, research, unread, bookmark, pinned, straße, strasse]\nis_unread: true\ncolor: green",
        );
        let original = fs::read(&path).unwrap();
        let mut article = read_article(dir.path(), "entry").await.unwrap();
        article.meta.tags = crate::domain::TagValues::Unknown;
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
            .await
            .unwrap();
        let (events, _) = flume::unbounded();
        let (annotations, _) = flume::unbounded();
        crate::embeddings::reconcile_entry(
            &article,
            &db,
            &events,
            &flume::unbounded().0,
            &annotations,
        )
        .await
        .unwrap();
        let cache = table(dir.path(), &lock).await;
        cache
            .update()
            .only_if("id = 'entry'")
            .column("topics", "['keep-topic']")
            .column(
                "vector",
                format!(
                    "arrow_cast([{}], 'FixedSizeList(384, Float32)')",
                    vec!["0.5"; 384].join(",")
                ),
            )
            .execute()
            .await
            .unwrap();
        // A bad file leaves the manifest pending; valid-file work remains durable.
        let bad = seed(dir.path(), "bad", "tags: invalid");
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(!report.errors.is_empty());
        assert_eq!(fs::read(&path).unwrap(), original);
        let first = crate::tags::Tags::read(dir.path()).await.unwrap();
        assert_eq!(first.tags.len(), 6);
        assert!(
            library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .migration_target()
                .is_some()
        );
        fs::write(&bad, document("tags: [Research]")).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(crate::tags::Tags::read(dir.path()).await.unwrap(), first);
        db.reload().await.unwrap();
        let row = db.find_entry_by_id("entry").await.unwrap().unwrap();
        assert_eq!(
            row.tags,
            first
                .resolver()
                .resolve(
                    &[
                        "Research", "unread", "bookmark", "pinned", "straße", "strasse"
                    ]
                    .map(String::from)
                )
                .unwrap()
        );
        assert_eq!(row.vector, Some(vec![0.5; 384]));
        assert_eq!(row.topics, vec!["keep-topic"]);
        assert_eq!(row.color, "green");
        assert!(row.is_unread);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(run_upgrade(dir.path(), &lock).await.errors.is_empty());
    }

    #[tokio::test]
    async fn tag_upgrade_012_only_interprets_markers_owned_by_that_format() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 12),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let path = seed(dir.path(), "entry", "tags: [unread, pinned, bookmark]");
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let (fm, _) = crate::md::parse_document(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(fm.tags, vec!["unread", "pinned"]);
        assert_eq!(fm.color.as_deref(), Some("blue"));
        assert_ne!(fm.is_unread, Some(true));
        let registry = crate::tags::Tags::read(dir.path()).await.unwrap();
        assert_eq!(registry.tags.len(), 2);
    }

    #[tokio::test]
    async fn tag_upgrade_crosses_batch_boundary_and_keeps_first_discovered_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 13),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let cache = table(dir.path(), &lock).await;
        seed_cache_rows(&cache, 0, 1027).await;
        let initial_version = cache.version().await.unwrap();
        for i in 0..1027 {
            seed(
                dir.path(),
                &format!("{i:012x}"),
                &format!("tags: [Research, RESEARCH, tag-{i}]"),
            );
        }
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let tags = crate::tags::Tags::read(dir.path()).await.unwrap();
        assert_eq!(tags.tags.len(), 1028);
        let research = tags.tags.iter().find(|t| t.name == "Research").unwrap();
        for i in [0, 1023, 1024, 1026] {
            let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
                .await
                .unwrap();
            let row = db
                .find_entry_by_id(&format!("{i:012x}"))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                row.tags,
                tags.resolver()
                    .resolve(&["Research".into(), format!("tag-{i}")])
                    .unwrap()
            );
            assert_eq!(row.tags[0], research.id);
        }
        let cache = table(dir.path(), &lock).await;
        let cache_versions = cache.version().await.unwrap() - initial_version;
        assert!(
            cache_versions <= 32,
            "two batches plus scalar-index maintenance produced {cache_versions} versions; writes must not scale with distinct tag combinations"
        );
        assert!(
            library::LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
    }
    async fn seed_cache_rows(cache: &lancedb::Table, start: usize, end: usize) {
        use arrow_array::builder::{ListBuilder, StringBuilder};
        use arrow_array::{
            ArrayRef, BooleanArray, FixedSizeListArray, Float32Array, RecordBatch,
            RecordBatchIterator, StringArray,
        };
        use arrow_schema::DataType;
        use std::sync::Arc;
        let schema = cache.schema().await.unwrap();
        let count = end - start;
        let columns: Vec<ArrayRef> = schema
            .fields()
            .iter()
            .map(|field| match field.data_type() {
                DataType::Utf8 => {
                    let values: Vec<String> = (start..end)
                        .map(|i| match field.name().as_str() {
                            "id" => format!("{i:012x}"),
                            "kind" => "entry".into(),
                            "source" => "https://example.org/a".into(),
                            "title" => "Example".into(),
                            "checksum" => "preserved-checksum".into(),
                            "color" => "green".into(),
                            _ => String::new(),
                        })
                        .collect();
                    Arc::new(StringArray::from(values)) as ArrayRef
                }
                DataType::Boolean => {
                    Arc::new(BooleanArray::from(vec![field.name() == "is_unread"; count]))
                        as ArrayRef
                }
                DataType::List(_) => {
                    let mut values = ListBuilder::new(StringBuilder::new());
                    for _ in 0..count {
                        if field.name() == "topics" {
                            values.values().append_value("preserved-topic");
                        }
                        values.append(true);
                    }
                    Arc::new(values.finish()) as ArrayRef
                }
                DataType::FixedSizeList(entity, width) => {
                    let values =
                        Float32Array::from_iter_values((0..count * *width as usize).map(|j| {
                            let n = (start as u32)
                                .wrapping_mul(*width as u32)
                                .wrapping_add(j as u32);
                            n.wrapping_mul(2654435761) as f32 / u32::MAX as f32
                        }));
                    Arc::new(FixedSizeListArray::new(
                        entity.clone(),
                        *width,
                        Arc::new(values),
                        None,
                    )) as ArrayRef
                }
                other => arrow_array::new_null_array(other, count),
            })
            .collect();
        let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
        cache
            .add(
                Box::new(RecordBatchIterator::new(vec![Ok(batch)], schema.clone()))
                    as Box<dyn arrow_array::RecordBatchReader + Send>,
            )
            .execute()
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn newer_app_finishes_an_interrupted_older_upgrade_from_mixed_files() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 9),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        drop(
            library::LibraryManifest::begin_upgrade(
                dir.path(),
                library::LibraryVersion::new(0, 12),
                &lock,
            )
            .unwrap(),
        );
        let first = seed(dir.path(), "first", "tags: [unread, bookmark, Research]");
        let second = seed(dir.path(), "second", "tags: [unread, bookmark, Research]");
        let raw = fs::read_to_string(&first).unwrap();
        // A prior process committed this file, then stopped before the next one.
        fs::write(&first, convert(&raw).unwrap().rendered.unwrap()).unwrap();
        let target = application_version();
        let report = upgrade_library(
            &LibraryLocation::local(dir.path()),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(report.errors.is_empty(), "{report:?}");
        let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert!(manifest.matches_version(target));
        let first_bytes = fs::read(&first).unwrap();
        let second_bytes = fs::read(&second).unwrap();
        for path in [&first, &second] {
            let content = fs::read_to_string(path).unwrap();
            let (article, body) = crate::md::parse_document(&content).unwrap();
            assert_eq!(article.is_unread, Some(true));
            assert_eq!(article.color.as_deref(), Some("blue"));
            assert_eq!(article.tags, vec!["Research"]);
            assert!(body.contains("Body"));
            assert!(content.contains("Irreplaceable"));
        }
        assert!(
            upgrade_library(
                &LibraryLocation::local(dir.path()),
                &lock,
                target,
                &async |html| Ok(html),
                |_| {}
            )
            .await
            .errors
            .is_empty()
        );
        assert_eq!(fs::read(&first).unwrap(), first_bytes);
        assert_eq!(fs::read(&second).unwrap(), second_bytes);
    }

    /// One scaling point. Run in separate processes for independent peak-memory
    /// measurements; fixture creation is excluded from migration elapsed time.
    #[tokio::test]
    #[ignore = "explicit migration scaling measurement; set XAGA_TAG_SCALE_ROWS"]
    async fn tag_upgrade_scaling_point() {
        use std::time::Instant;
        let rows: usize = std::env::var("XAGA_TAG_SCALE_ROWS")
            .unwrap_or_else(|_| "8192".into())
            .parse()
            .unwrap();
        assert!(rows > 0);
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path();
        let lock = library::acquire_lock(&LibraryLocation::local(lib)).unwrap();
        library::LibraryManifest::begin_upgrade(lib, library::LibraryVersion::new(0, 13), &lock)
            .unwrap()
            .unwrap()
            .complete()
            .unwrap();
        fs::create_dir_all(library::entry_path(lib, "fixture").parent().unwrap()).unwrap();
        let raw = document("tags: [Research, RESEARCH]\nis_unread: true\ncolor: green");
        let cache = table(lib, &lock).await;
        let setup = Instant::now();
        for start in (0..rows).step_by(32768) {
            let end = (start + 32768).min(rows);
            for i in start..end {
                fs::write(library::entry_path(lib, &format!("{i:012x}")), &raw).unwrap();
            }
            seed_cache_rows(&cache, start, end).await;
        }
        for column in ["id", "kind"] {
            cache
                .create_index(&[column], lancedb::index::Index::BTree(Default::default()))
                .execute()
                .await
                .unwrap();
        }
        println!(
            "tag_curve rows={rows} setup_ms={}",
            setup.elapsed().as_millis()
        );
        let initial_version = cache.version().await.unwrap();
        let started = Instant::now();
        let report = run_upgrade(lib, &lock).await;
        let migration_ms = started.elapsed().as_millis();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.unchanged, rows);
        assert_eq!(report.reconciled, rows);
        let registry = crate::tags::Tags::read(lib).await.unwrap();
        assert_eq!(registry.tags.len(), 1);
        assert_eq!(registry.tags[0].name, "Research");
        let cache = table(lib, &lock).await;
        let commits = cache.version().await.unwrap() - initial_version;
        assert_eq!(cache.count_rows(Some(format!("kind = 'entry' AND array_contains(tags, '{}') AND array_length(tags) = 1 AND color = 'green' AND is_unread = true AND checksum = 'preserved-checksum' AND array_contains(topics, 'preserved-topic')", registry.tags[0].id))).await.unwrap(), rows);
        assert_eq!(
            fs::read_to_string(library::entry_path(lib, "000000000000")).unwrap(),
            raw
        );
        assert!(
            library::LibraryManifest::read(lib)
                .unwrap()
                .unwrap()
                .matches_version(application_version())
        );
        let started = Instant::now();
        let retry = run_upgrade(lib, &lock).await;
        assert!(retry.errors.is_empty());
        assert_eq!(retry.reconciled, 0);
        assert_eq!(crate::tags::Tags::read(lib).await.unwrap(), registry);
        println!(
            "tag_curve rows={rows} migration_ms={migration_ms} cache_commits={commits} completed_retry_ms={}",
            started.elapsed().as_millis()
        );
    }
}

#[cfg(test)]
mod annotation_tag_upgrade_tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn annotation_tag_upgrade_preserves_pending_transitions_and_retries_validation() {
        let dir = tempfile::tempdir().unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        fs::create_dir_all(dir.path().join("metadata")).unwrap();
        library::LibraryManifest::begin_upgrade(
            dir.path(),
            library::LibraryVersion::new(0, 15),
            &lock,
        )
        .unwrap()
        .unwrap()
        .complete()
        .unwrap();
        let tag_path = library::tags_path(dir.path());
        fs::write(&tag_path, "tags: [invalid").unwrap();
        let failed = run_upgrade(dir.path(), &lock).await;
        assert!(!failed.errors.is_empty());
        let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(
            manifest.format_version(),
            Some(library::LibraryVersion::new(0, 15))
        );
        assert_eq!(manifest.migration_target(), Some(application_version()));
        let transition = "tags:\n- id: 46fa4a27-1ddf-448a-a5e6-95691a29c602\n  name: Current\ntransitions:\n- type: rename\n  revision: 0\n  id: 46fa4a27-1ddf-448a-a5e6-95691a29c602\n  old_name: Previous\n  files:\n    complete: false\n    pending: [parent]\n";
        fs::write(&tag_path, transition).unwrap();
        let report = run_upgrade(dir.path(), &lock).await;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(fs::read_to_string(&tag_path).unwrap(), transition);
        let manifest = library::LibraryManifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(manifest.format_version(), Some(application_version()));
        assert_eq!(manifest.migration_target(), None);
        assert!(!dir.path().join("embeddings.lance").exists());
        assert!(run_upgrade(dir.path(), &lock).await.errors.is_empty());
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UpgradePhase {
    BackingUp,
    Preparing,
    Converting,
    Finishing,
}

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct UpgradeProgress {
    #[cfg_attr(feature = "typescript", ts(inline))]
    pub phase: UpgradePhase,
    pub converted: usize,
    pub unchanged: usize,
    pub reconciled: usize,
}
impl UpgradeProgress {
    pub(super) fn from_report(phase: UpgradePhase, report: &UpgradeReport) -> Self {
        Self {
            phase,
            converted: report.converted,
            unchanged: report.unchanged,
            reconciled: report.reconciled,
        }
    }
}
#[cfg(test)]
fn application_version() -> library::LibraryVersion {
    library::LibraryVersion::new(
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
    )
}
#[cfg(test)]
async fn run_upgrade(dir: &Path, lock: &FileLock) -> UpgradeReport {
    upgrade_library(
        &library::LibraryLocation::local(dir),
        lock,
        application_version(),
        &async |html| Ok(html),
        |_| {},
    )
    .await
}

#[cfg(test)]
mod resource_reference_tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn upgrades_selected_live_and_trashed_entries_with_recoverable_writes() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let old = library::LibraryVersion::new(0, 27);
        let target = library::LibraryVersion::new(0, 28);
        let lock = library::open(&LibraryLocation::local(root), old)
            .unwrap()
            .unwrap();
        let id = crate::util::url_hash12("https://example.org/paper");
        let orphan = crate::util::url_hash12("https://example.org/orphan");
        let trash = library::trash_dir(root);
        let source = "---
source: https://example.org/paper
custom: '001' # retain
---

Exact body
";
        for location in [root, trash.as_path()] {
            fs::create_dir_all(library::pdfs_dir(location)).unwrap();
            fs::write(library::pdf_path(location, &id), b"%PDF-existing").unwrap();
        }
        fs::create_dir_all(library::entry_path(root, &id).parent().unwrap()).unwrap();
        let live = library::entry_path(root, &id);
        let shadowed = library::pdf_entry_path(root, &id);
        let trashed = library::pdf_entry_path(&trash, &id);
        for path in [&live, &shadowed, &trashed] {
            fs::write(path, source).unwrap();
        }
        fs::write(library::pdf_path(root, &orphan), b"%PDF-orphan").unwrap();

        faults()
            .lock()
            .unwrap()
            .insert((trashed.clone(), "resource_reference".into()));
        let failed = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert_eq!(failed.errors.len(), 1);
        assert_eq!(
            library::LibraryManifest::read(root)
                .unwrap()
                .unwrap()
                .format_version(),
            Some(old)
        );
        let converted = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(converted.errors.is_empty(), "{:?}", converted.errors);
        assert_eq!(converted.converted, 1);
        for path in [live, trashed] {
            let raw = fs::read_to_string(path).unwrap();
            assert!(raw.contains("custom: '001' # retain"));
            assert!(raw.ends_with(
                "

Exact body
"
            ));
            let fm = crate::md::parse_document(&raw).unwrap().0;
            assert_eq!(
                fm.resource_reference.as_deref(),
                Some(library::resource_reference(&id).as_str())
            );
        }
        assert_eq!(fs::read_to_string(shadowed).unwrap(), source);
        assert_eq!(
            fs::read(library::pdf_path(root, &orphan)).unwrap(),
            b"%PDF-orphan"
        );
        assert!(!library::pdf_entry_path(root, &orphan).exists());
    }
}

#[cfg(test)]
mod smart_folder_criteria_tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn upgrade_to_0_29_removes_retired_smart_folder_criteria() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let old = library::LibraryVersion::new(0, 28);
        let target = library::LibraryVersion::new(0, 29);
        let lock = library::open(&LibraryLocation::local(root), old)
            .unwrap()
            .unwrap();
        let path = library::smart_folders_path(root);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"[{"id":"dated","name":"Dated","criteria":{"readStatus":"unread","colors":["red"],"documentType":"pdf","dateRange":{"type":"lastSevenDays"}}},{"id":"typed","name":"Typed","criteria":{"documentType":null}},{"id":"plain","name":"Plain","criteria":{"tagIds":["tag"]}}]"#,
        )
        .unwrap();

        faults()
            .lock()
            .unwrap()
            .insert((path.clone(), "smart_folder_criteria".into()));
        let failed = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert_eq!(failed.errors.len(), 1, "{failed:?}");
        let upgraded = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(upgraded.errors.is_empty(), "{upgraded:?}");
        assert_eq!(upgraded.converted, 1);

        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let folders = saved.as_array().unwrap();
        assert_eq!(folders.len(), 3);
        for folder in folders {
            let criteria = folder["criteria"].as_object().unwrap();
            assert!(!criteria.contains_key("documentType"), "{folder}");
            assert!(!criteria.contains_key("dateRange"), "{folder}");
        }
        assert_eq!(folders[0]["criteria"]["readStatus"], "unread");
        assert_eq!(folders[0]["criteria"]["colors"][0], "red");
        assert_eq!(folders[2]["criteria"]["tagIds"][0], "tag");
        assert_eq!(
            library::LibraryManifest::read(root)
                .unwrap()
                .unwrap()
                .format_version(),
            Some(target)
        );
    }
}

#[cfg(test)]
mod reading_history_tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn upgrade_to_0_32_moves_visits_to_one_file() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let target = library::LibraryVersion::new(0, 32);
        let lock = library::open(
            &LibraryLocation::local(root),
            library::LibraryVersion::new(0, 31),
        )
        .unwrap()
        .unwrap();
        let history = root.join(library::METADATA_SUBDIR).join("reading-history");
        let folder = history.join("visits");
        for (visit, contents) in [
            (
                "a1b2c3d4e5f6/1798140671881204.visit",
                r#"{"articleView":"reader"}"#,
            ),
            ("a1b2c3d4e5f6/1798140604123456.visit", ""),
            (
                "0123456789ab/1798140604123457.visit",
                r#"{"articleView":"summary"}"#,
            ),
            ("0123456789ab/1798140604123458.visit", "damaged"),
            // Neither of these is a visit to an article.
            ("0123456789ab/notes.txt", ""),
            ("another/1798140604123456.visit", ""),
        ] {
            let path = folder.join(visit);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        faults()
            .lock()
            .unwrap()
            .insert((folder.clone(), "history_converted".into()));
        let failed = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert_eq!(failed.errors.len(), 1, "{failed:?}");
        assert!(folder.is_dir());
        let upgraded = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(upgraded.errors.is_empty(), "{upgraded:?}");
        assert_eq!(upgraded.converted, 1);
        assert!(!folder.exists());
        assert_eq!(
            fs::read_to_string(history.join("visits.log")).unwrap(),
            "xaga-history\n\
             1798140604123456 a1b2c3d4e5f6\n\
             1798140604123457 0123456789ab S\n\
             1798140604123458 0123456789ab\n\
             1798140671881204 a1b2c3d4e5f6 R"
        );
    }
}
