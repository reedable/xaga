//! Comments were stored as `note` until 0.35, for an article and for each annotation.
//! Only this upgrade reads that name.
use std::{collections::BTreeMap, path::Path};

use futures::StreamExt;
use noyalib::{ParserConfig, Value, cst::SyntaxKind, policy::DenyAnchors};
use serde_json::{Map, Value as Json};

use super::{
    CACHE_BATCH_SIZE, Error, FileLock, UpgradePhase, UpgradeProgress, UpgradeReport, checkpoint,
    migration_tokens, patch_migration_fields, read_bounded, write_atomic,
};
use crate::{library, md, persistence::documents};

const OLD: &str = "note";
const NEW: &str = "comment";

#[derive(Debug, PartialEq)]
enum Renamed {
    Unchanged,
    /// An article or annotation has its own `comment` beside a `note`, so neither can be
    /// chosen for the user, or one that is not text, which cannot be read as a comment.
    Conflict,
    Document(String),
}

/// Rename the comments of every article file, including those in Trash. A file with a
/// conflicting `comment` of its own is left as it is and listed in the report.
pub(super) async fn rename(
    dir: &Path,
    lock: &FileLock,
    source: Option<library::LibraryVersion>,
    target: library::LibraryVersion,
    report: &mut UpgradeReport,
    progress: &(impl Fn(UpgradeProgress) + Send + Sync),
) {
    let version = library::LibraryVersion::new(0, 35);
    if target < version || source.is_some_and(|source| source >= version) {
        return;
    }
    if let Err(error) = library::check_trash_entry_roots(dir) {
        report.errors.push(format!("comments in Trash: {error}"));
        return;
    }
    let trash = library::trash_dir(dir);
    let documents = library::scan_entry_documents(dir).chain(library::scan_entry_documents(&trash));
    futures::pin_mut!(documents);
    let mut scanned = 0usize;
    while let Some(document) = documents.next().await {
        let result = document.map_err(Error::from).and_then(|(path, _)| {
            rename_file(&path, lock)
                .map(|renamed| (path.clone(), renamed))
                .map_err(|error| format!("{}: {error}", path.display()).into())
        });
        match result {
            Ok((_, Renamed::Unchanged)) => {}
            Ok((_, Renamed::Document(_))) => report.converted += 1,
            Ok((path, Renamed::Conflict)) => report.skipped.push(
                path.strip_prefix(dir)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            ),
            Err(error) => report
                .errors
                .push(format!("comments: {error}; rerun library upgrade")),
        }
        scanned += 1;
        if scanned.is_multiple_of(CACHE_BATCH_SIZE) {
            progress(UpgradeProgress::from_report(
                UpgradePhase::Converting,
                report,
            ));
        }
    }
    report.skipped.sort_unstable();
}

fn rename_file(path: &Path, lock: &FileLock) -> Result<Renamed, Error> {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err("expected a regular article file".into());
    }
    let raw = read_bounded(path)?;
    let renamed = rename_comments(&raw)?;
    if let Renamed::Document(rendered) = &renamed {
        checkpoint(path, "comment_rename")?;
        write_atomic(path, rendered, lock)?;
    }
    Ok(renamed)
}

/// Whether the text could hold the key, so that a file without it is never parsed.
pub(super) fn may_have_key(yaml: &str, key: &str) -> bool {
    yaml.match_indices(key).any(|(at, _)| {
        yaml[at + key.len()..]
            .trim_start_matches(['"', '\''])
            .trim_start()
            .starts_with(':')
    })
}

/// The offsets of the YAML between the delimiters.
pub(super) fn header(raw: &str) -> Option<(usize, usize)> {
    let start = raw.len() - raw.trim_start().len() + 4;
    let rest = raw.trim_start().strip_prefix("---\n")?;
    Some((start, start + rest.find("\n---\n")?))
}

pub(super) fn parse(yaml: &str) -> Result<Map<String, Json>, Error> {
    let config = ParserConfig::strict().with_policy(DenyAnchors);
    let fields: BTreeMap<String, Value> = noyalib::from_str_with_config(yaml, &config)?;
    match serde_json::to_value(fields)? {
        Json::Object(fields) => Ok(fields),
        _ => Err("frontmatter is not a mapping".into()),
    }
}

/// The article's fields, then those of each annotation with its index.
fn commentables(
    fields: &mut Map<String, Json>,
    mut visit: impl FnMut(Option<usize>, &mut Map<String, Json>),
) {
    visit(None, fields);
    if let Some(Json::Array(annotations)) = fields.get_mut("annotations") {
        for (index, annotation) in annotations.iter_mut().enumerate() {
            if let Json::Object(annotation) = annotation {
                visit(Some(index), annotation);
            }
        }
    }
}

fn rename_comments(raw: &str) -> Result<Renamed, Error> {
    let Some((start, end)) = header(raw) else {
        return Ok(Renamed::Unchanged);
    };
    let may_have_old_key = may_have_key(&raw[start..end], OLD);
    if !may_have_old_key && !may_have_key(&raw[start..end], NEW) {
        return Ok(Renamed::Unchanged);
    }
    let mut expected = match parse(&raw[start..end]) {
        Ok(fields) => fields,
        // A malformed file that has no comment to rename does not hold up the upgrade.
        Err(_) if !may_have_old_key => return Ok(Renamed::Unchanged),
        Err(error) => return Err(error),
    };
    let (mut conflict, mut renamed, mut removed) = (false, Vec::new(), Vec::new());
    commentables(&mut expected, |index, fields| {
        conflict |= fields
            .get(NEW)
            .is_some_and(|own| fields.contains_key(OLD) || !(own.is_string() || own.is_null()));
        let Some(comment) = fields.remove(OLD) else {
            return;
        };
        if comment == "" {
            // There is no comment, and Xaga never writes an empty one.
            removed.push(index);
        } else {
            fields.insert(NEW.into(), comment);
            renamed.push(index);
        }
    });
    if conflict {
        return Ok(Renamed::Conflict);
    }
    if renamed.is_empty() && removed.is_empty() {
        return Ok(Renamed::Unchanged);
    }

    let mut rendered = raw.to_owned();
    for index in removed {
        rendered = match index {
            Some(index) => documents::render_annotation_field(&rendered, index, OLD, None)?,
            None => {
                let (start, end) = header(&rendered).ok_or("missing frontmatter")?;
                let yaml = patch_migration_fields(&rendered[start..end], &BTreeMap::new(), &[OLD])?;
                format!(
                    "{}{}{}",
                    &rendered[..start],
                    yaml.trim_end_matches('\n'),
                    &rendered[end..]
                )
            }
        };
    }
    let (start, end) = header(&rendered).ok_or("missing frontmatter")?;
    let mut keys = old_keys(&rendered[start..end], &renamed)?;
    keys.sort_unstable_by(|a, b| b.cmp(a));
    for (key_start, key_end) in keys {
        rendered.replace_range(start + key_start..start + key_end, NEW);
    }

    let (start, end) = header(&rendered).ok_or("missing frontmatter")?;
    if parse(&rendered[start..end])? != expected
        || (md::parse_document(raw).is_ok() && md::parse_document(&rendered).is_err())
    {
        return Err("renaming the comment would change other content".into());
    }
    Ok(Renamed::Document(rendered))
}

/// The byte range of the old key in the article (`None`) and in each annotation listed.
/// Only the key is replaced, so the comment keeps its quoting and layout.
fn old_keys(yaml: &str, owners: &[Option<usize>]) -> Result<Vec<(usize, usize)>, Error> {
    let document = noyalib::cst::parse_document(yaml)?;
    let mut tokens = Vec::new();
    migration_tokens(document.syntax(), yaml, 0, &mut tokens);
    owners
        .iter()
        .map(|owner| {
            let path = match owner {
                Some(index) => format!("annotations[{index}].{OLD}"),
                None => OLD.to_owned(),
            };
            let Some((value, _)) = document.span_at(&path) else {
                return empty_key(yaml, *owner, &tokens);
            };
            let colon = tokens
                .iter()
                .rposition(|(kind, at, _)| *kind == SyntaxKind::ColonIndicator && *at < value)
                .filter(|colon| *colon > 0)
                .ok_or("comment has no key")?;
            let (_, start, end) = tokens[colon - 1];
            if noyalib::from_str::<String>(&yaml[start..end])? != OLD {
                return Err("comment key span mismatch".into());
            }
            Ok((start, end))
        })
        .collect()
}

/// The key of a comment without a value (`note:`), which has no span. Renaming any other
/// key does not give this owner the new name.
fn empty_key(
    yaml: &str,
    owner: Option<usize>,
    tokens: &[(SyntaxKind, usize, usize)],
) -> Result<(usize, usize), Error> {
    for pair in tokens.windows(2) {
        let (_, start, end) = pair[0];
        if pair[1].0 != SyntaxKind::ColonIndicator
            || yaml[start..end].trim_matches(['"', '\'']) != OLD
        {
            continue;
        }
        let mut found = false;
        let mut fields = parse(&format!("{}{NEW}{}", &yaml[..start], &yaml[end..]))?;
        commentables(&mut fields, |index, fields| {
            found |= index == owner && fields.contains_key(NEW);
        });
        if found {
            return Ok((start, end));
        }
    }
    Err("comment has no key".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    fn renamed(raw: &str) -> String {
        match rename_comments(raw).unwrap() {
            Renamed::Document(rendered) => rendered,
            other => panic!("{other:?} for {raw}"),
        }
    }

    #[test]
    fn only_the_key_changes_in_every_layout() {
        for raw in [
            "---\nid: a\nnote: Mine # kept\ntags: [note, 'note: x']\n---\n\nnote: body\n",
            "---\n\"note\": \"Quoted: \\\"text\\\"\"\nid: a\n---\nBody\n",
            "---\nid: a\nnote: |-\n  First\n\n  note: second\ntitle: T\n---\nBody\n",
            "---\nid: a\nnote: >\n  Folded\n  text\n---\nBody\n",
            "---\nid: a\nnote:\n  Plain text\n  on two lines\n---\nBody\n",
            "---\n{id: a, note: 'Flow', title: T}\n---\nBody\n",
            "---\nid: a\nannotations:\n- id: note\n  text:\n  - note\n  occurrence:\n  - 0\n  color: red\n  note: Passage\n  created_at: c\n- id: b\n  text: [x]\n  occurrence: [0]\n  color: red\n  created_at: c\nnote: Mine\n---\nBody\n",
            "---\nid: a\nannotations: [{id: x, text: [t], occurrence: [0], color: red, note: \"P\", created_at: c}]\ncustom: {note: theirs}\n---\nBody\n",
            "---\r\nid: a\n---\n",
        ] {
            let Some((start, end)) = header(raw) else {
                assert_eq!(rename_comments(raw).unwrap(), Renamed::Unchanged);
                continue;
            };
            let mut before = parse(&raw[start..end]).unwrap();
            let mut comments = 0;
            commentables(&mut before, |_, fields| {
                if let Some(comment) = fields.remove(OLD) {
                    fields.insert(NEW.into(), comment);
                    comments += 1;
                }
            });
            let after = renamed(raw);
            let (start, end) = header(&after).unwrap();
            assert_eq!(parse(&after[start..end]).unwrap(), before);
            // Every other byte is kept, except quotes around the key itself.
            let quotes = if raw.contains("\"note\":") { 2 } else { 0 };
            assert_eq!(after.len(), raw.len() + 3 * comments - quotes, "{after}");
            assert_eq!(rename_comments(&after).unwrap(), Renamed::Unchanged);
        }
    }

    #[test]
    fn an_empty_comment_reads_as_none() {
        for empty in ["''", "\"\"", "null", "~", ""] {
            let raw = format!(
                "---\nid: a\ncustom:\n  note: {empty}\nnote: {empty}\ntitle: T\nannotations:\n  - id: x\n    text: [t]\n    occurrence: [0]\n    color: red\n    note: {empty}\n    created_at: c\n---\n\nBody\n"
            );
            let rendered = renamed(&raw);
            let (start, end) = header(&rendered).unwrap();
            commentables(&mut parse(&rendered[start..end]).unwrap(), |_, fields| {
                assert!(!fields.contains_key(OLD), "{rendered}");
                assert!(fields.get(NEW).is_none_or(Json::is_null), "{rendered}");
            });
            assert!(rendered.contains(&format!("custom:\n  note: {empty}\n")));
            let (fm, body) = md::parse_document(&rendered).unwrap();
            assert_eq!((fm.title.as_str(), body.as_str()), ("T", "Body"));
            assert_eq!((fm.comment, &fm.annotations[0].comment), (None, &None));
        }
    }

    #[test]
    fn a_conflicting_comment_leaves_the_file_unchanged() {
        let annotation = |fields: &str| {
            format!(
                "---\nid: a\nnote: Mine\nannotations:\n  - id: x\n    text: [t]\n    occurrence: [0]\n    color: red\n    created_at: c\n{fields}---\nBody\n"
            )
        };
        for raw in [
            "---\nid: a\nnote: Mine\ncomment: Theirs\n---\nBody\n".to_owned(),
            "---\nid: a\nnote: ''\ncomment: Theirs\n---\nBody\n".to_owned(),
            annotation("    note: Old\n    comment: Theirs\n"),
            // Alone, but not text: the article could not be read with it.
            "---\nid: a\ncomment: [Theirs]\n---\nBody\n".to_owned(),
            "---\nid: a\ncomment: 5\n---\nBody\n".to_owned(),
        ] {
            assert_eq!(rename_comments(&raw).unwrap(), Renamed::Conflict);
        }
        // Different owners do not conflict.
        let rendered = renamed(&annotation("    comment: Theirs\n"));
        let (fm, _) = md::parse_document(&rendered).unwrap();
        assert_eq!(fm.comment.as_deref(), Some("Mine"));
        assert_eq!(fm.annotations[0].comment.as_deref(), Some("Theirs"));
    }

    #[test]
    fn a_malformed_file_fails_only_when_it_may_have_a_comment() {
        assert!(rename_comments("---\ntags: [broken\nnote: Mine\n---\nBody\n").is_err());
        for raw in [
            "not an article",
            "---\ntags: [broken\ncomment: Theirs\n---\nBody with note: x\n",
            "---\nid: a\ncomment: Theirs\n---\nBody\n",
        ] {
            assert_eq!(rename_comments(raw).unwrap(), Renamed::Unchanged);
        }
    }

    fn target() -> library::LibraryVersion {
        library::LibraryVersion::new(0, 35)
    }

    fn article(comments: &str, annotation: &str) -> String {
        format!(
            "---\nsource: https://example.org/a\ntitle: T\ncreated: 2026-01-01T00:00:00Z\n{comments}annotations:\n  - id: passage\n    text: [selection]\n    occurrence: [0]\n    color: yellow\n{annotation}    created_at: 2026-01-01T00:00:00Z\n---\n\nBody\n"
        )
    }

    fn write(path: &Path, raw: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, raw).unwrap();
    }

    fn version(dir: &Path) -> Option<library::LibraryVersion> {
        library::LibraryManifest::read(dir)
            .unwrap()
            .unwrap()
            .format_version()
    }

    #[tokio::test]
    async fn upgrade_renames_live_trashed_and_pdf_comments_from_every_source_version() {
        for minor in [18, 20, 27, 34] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let lock = library::open(
                &LibraryLocation::local(root),
                library::LibraryVersion::new(0, minor),
            )
            .unwrap()
            .unwrap();
            let trash = library::trash_dir(root);
            let paper = crate::util::url_hash12("https://example.org/paper");
            std::fs::create_dir_all(library::pdfs_dir(root)).unwrap();
            std::fs::write(library::pdf_path(root, &paper), b"%PDF-existing").unwrap();
            let mut paths = vec![library::pdf_entry_path(root, &paper)];
            paths.extend(
                [(root, "live"), (trash.as_path(), "trashed")]
                    .map(|(location, id)| library::entry_path(location, id)),
            );
            for path in &paths {
                write(path, &article("note: Mine\n", "    note: Passage\n"));
            }
            let report = super::super::upgrade_library(
                &LibraryLocation::local(root),
                &lock,
                target(),
                &async |html| Ok(html),
                |_| {},
            )
            .await;
            assert!(report.errors.is_empty(), "0.{minor}: {report:?}");
            assert!(report.skipped.is_empty());
            for path in &paths {
                let raw = std::fs::read_to_string(path).unwrap();
                let (fm, body) = md::parse_document(&raw).unwrap();
                assert_eq!(fm.comment.as_deref(), Some("Mine"), "0.{minor}: {raw}");
                assert_eq!(fm.annotations[0].comment.as_deref(), Some("Passage"));
                assert!(!raw.contains("note:"));
                assert_eq!(body, "Body");
            }
            assert_eq!(version(root), Some(target()));
        }
    }

    #[tokio::test]
    async fn a_skipped_file_is_listed_and_does_not_hold_up_the_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lock = library::open(
            &LibraryLocation::local(root),
            library::LibraryVersion::new(0, 34),
        )
        .unwrap()
        .unwrap();
        let conflicting = library::entry_path(root, "conflicting");
        let trashed = library::entry_path(&library::trash_dir(root), "conflicting");
        let other = library::entry_path(root, "other");
        let on_article = article("note: Mine\ncomment: Theirs\n", "    note: Passage\n");
        let on_annotation = article("note: Mine\n", "    note: Passage\n    comment: Theirs\n");
        write(&conflicting, &on_article);
        write(&trashed, &on_annotation);
        write(&other, &article("note: Mine\n", ""));

        let report = super::super::upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target(),
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(report.errors.is_empty(), "{report:?}");
        let mut expected = [&conflicting, &trashed]
            .map(|path| path.strip_prefix(root).unwrap().display().to_string());
        expected.sort_unstable();
        assert_eq!(report.skipped, expected);
        assert_eq!(std::fs::read_to_string(conflicting).unwrap(), on_article);
        assert_eq!(std::fs::read_to_string(trashed).unwrap(), on_annotation);
        assert!(
            std::fs::read_to_string(other)
                .unwrap()
                .contains("comment: Mine\n")
        );
        assert_eq!(version(root), Some(target()));
    }

    #[tokio::test]
    async fn an_interrupted_rename_finishes_on_the_next_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let old = library::LibraryVersion::new(0, 34);
        let lock = library::open(&LibraryLocation::local(root), old)
            .unwrap()
            .unwrap();
        let raw = article("note: Mine\n", "    note: Passage\n");
        let conflicting = article("note: Mine\ncomment: Theirs\n", "");
        let paths = ["first", "second"].map(|id| library::entry_path(root, id));
        for path in &paths {
            write(path, &raw);
        }
        write(&library::entry_path(root, "conflicting"), &conflicting);
        super::super::faults()
            .lock()
            .unwrap()
            .insert((paths[1].clone(), "comment_rename".into()));

        let failed = super::super::upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target(),
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert_eq!(failed.errors.len(), 1, "{failed:?}");
        assert_eq!(version(root), Some(old));
        assert_eq!(std::fs::read_to_string(&paths[1]).unwrap(), raw);
        let first = std::fs::read_to_string(&paths[0]).unwrap();
        assert!(first.contains("comment: Mine\n") && first.contains("comment: Passage\n"));

        let finished = super::super::upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            target(),
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(finished.errors.is_empty(), "{finished:?}");
        assert_eq!((finished.converted, finished.skipped.len()), (1, 1));
        for path in &paths {
            assert_eq!(std::fs::read_to_string(path).unwrap(), first);
        }
        assert_eq!(version(root), Some(target()));
    }

    #[test]
    fn a_renamed_annotation_comment_keeps_its_embedding() {
        let annotation = crate::types::Annotation {
            id: "passage".into(),
            title: "selection".into(),
            reference: "a".into(),
            tag_ids: Default::default(),
            tags: Default::default(),
            text: vec!["selection".into()],
            occurrence: vec![0],
            color: "yellow".into(),
            comment: Some("Passage".into()),
            created_at: String::new(),
        };
        // The checksum that 0.34 stored for this passage and its `note`.
        assert_eq!(
            crate::embeddings::pipeline::annotation_checksum(&annotation),
            hex::encode(<sha2::Sha256 as sha2::Digest>::digest(
                b"selection\n\nPassage"
            ))
        );
    }
}
