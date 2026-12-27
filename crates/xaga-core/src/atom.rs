//! Intersection of Atom and domain
//! File system concerns should be managed by `persistence` layer

use std::collections::HashSet;

use chrono::{DateTime, FixedOffset, Utc};

use crate::feed_sanitizer::{strip_html, strip_text, strip_to_text};
use crate::types::{ArticleView, Entry, Feed, ManagedEntity as _};
use crate::util::{feed_entry_id, normalize_url, url_hash12};

/// Use atom_syndication for serializing and persisting Feed data in .atom (XML) format.
/// Reads and write the local .atom files.
use atom_syndication as atom_persistence;
/// Use feed_rs for parsing incoming atom, rss, json.
/// Parses payload fetched from remote untrusted sites.
use feed_rs as atom_parser;

use atom_parser::model::Feed as IncomingAtom;
/// The `.atom` storage format. `Atom`/`AtomEntry` are xaga's names for the `atom_persistence`
/// feed/entry types; `atom.rs` is the only module that references `atom_persistence` directly — the
/// rest of the crate uses these names.
pub(crate) use atom_persistence::Entry as AtomEntry;
pub(crate) use atom_persistence::Feed as Atom;

/// Namespace for Xaga-owned fields in locally persisted Atom documents.
pub(crate) const XAGA_NAMESPACE: &str = "urn:xaga:atom";

fn get_local_id(atom: &Atom) -> Result<Option<&str>, String> {
    let mut ids = local_fields(atom, "id");
    let Some(field) = ids.next() else {
        return Ok(None);
    };
    let id = field.value.as_deref().ok_or("empty local Feed identity")?;
    if ids.next().is_some()
        || !field.children.is_empty()
        || !crate::persistence::entries::is_safe_id(id)
    {
        return Err("invalid local Feed identity".into());
    }
    Ok(Some(id))
}

fn local_fields<'a>(
    atom: &'a Atom,
    name: &'a str,
) -> impl Iterator<Item = &'a atom_persistence::extension::Extension> {
    atom.extensions
        .iter()
        .filter(|(prefix, _)| {
            atom.namespaces
                .get(*prefix)
                .is_some_and(|uri| uri == XAGA_NAMESPACE)
        })
        .flat_map(move |(_, fields)| fields.get(name).into_iter().flatten())
}

pub(crate) fn resolve_local_id(atom: &Atom, path: &std::path::Path) -> Result<String, String> {
    crate::persistence::identity::resolve(get_local_id(atom)?, path)
}

pub(crate) fn ensure_local_id(atom: &mut Atom, path: &std::path::Path) -> Result<bool, String> {
    let id = resolve_local_id(atom, path)?;
    if get_local_id(atom)?.is_some() {
        return Ok(false);
    }
    set_local_id(atom, &id);
    Ok(true)
}

fn set_local_id(atom: &mut Atom, id: &str) {
    set_local_field(atom, "id", id);
}

pub(crate) fn feed_created_at(atom: &Atom) -> Option<&str> {
    local_fields(atom, "created_at").next()?.value.as_deref()
}

pub(crate) fn set_feed_created_at(atom: &mut Atom, created_at: &str) {
    set_local_field(atom, "created_at", created_at);
}

pub(crate) fn feed_article_view(atom: &Atom) -> Option<ArticleView> {
    match local_fields(atom, "article_view")
        .next()?
        .value
        .as_deref()?
    {
        "summary" => Some(ArticleView::Summary),
        "reader" => Some(ArticleView::Reader),
        _ => None,
    }
}

pub(crate) fn set_feed_article_view(atom: &mut Atom, view: Option<ArticleView>) {
    for (prefix, fields) in &mut atom.extensions {
        if atom
            .namespaces
            .get(prefix)
            .is_some_and(|uri| uri == XAGA_NAMESPACE)
        {
            fields.remove("article_view");
        }
    }
    if let Some(view) = view {
        set_local_field(
            atom,
            "article_view",
            match view {
                ArticleView::Summary => "summary",
                ArticleView::Reader => "reader",
            },
        );
    }
}

fn local_namespace_prefix(atom: &mut Atom) -> String {
    atom.namespaces
        .iter()
        .find(|(_, uri)| uri.as_str() == XAGA_NAMESPACE)
        .map(|(prefix, _)| prefix.clone())
        .unwrap_or_else(|| {
            let mut prefix = "xaga".to_owned();
            while atom.namespaces.contains_key(&prefix) {
                prefix.push('_');
            }
            atom.namespaces
                .insert(prefix.clone(), XAGA_NAMESPACE.into());
            prefix
        })
}

fn set_local_field(atom: &mut Atom, name: &str, value: &str) {
    let prefix = local_namespace_prefix(atom);
    let field = atom_persistence::extension::Extension {
        name: format!("{prefix}:{name}"),
        value: Some(value.into()),
        ..Default::default()
    };
    atom.extensions
        .entry(prefix)
        .or_default()
        .insert(name.into(), vec![field]);
}

// ── raw → Atom (parse) ─────────────────────────────────────────────────────────

/// Parse locally stored Atom XML file into an `Atom`. Returns the parse error message as a `String`
/// so this layer stays free of the persistence error type; the caller maps it into its own error.
pub fn parse_atom(xml: &str) -> Result<Atom, String> {
    parse_atom_with_diagnostic(xml).map_err(|(error, _)| error)
}

/// The second error field describes the parser stage without quoting XML.
pub(crate) fn parse_atom_with_diagnostic(xml: &str) -> Result<Atom, (String, String)> {
    let sanitized = fix_bare_ampersands(xml);
    let (normalized, saved_id) = normalize_local_namespaces(&sanitized)?;
    let mut atom = normalized.parse::<Atom>().map_err(|error| {
        use atom_syndication::Error;
        let diagnostic = match &error {
            Error::Xml(_) => "invalid Atom XML",
            Error::InvalidStartTag => "missing Atom feed opening tag",
            Error::Eof => "unexpected end of Atom feed",
            Error::WrongDatetime(_) => "invalid Atom timestamp (expected RFC 3339)",
            Error::WrongAttribute { .. } => "invalid Atom attribute value",
            _ => "invalid Atom feed structure",
        };
        (error.to_string(), diagnostic.into())
    })?;
    // The storage library trims extension text. Local IDs retain their exact
    // saved characters, including whitespace, just as Markdown IDs do.
    if let Some(saved_id) = saved_id {
        for (prefix, fields) in &mut atom.extensions {
            if atom
                .namespaces
                .get(prefix)
                .is_some_and(|uri| uri == XAGA_NAMESPACE)
            {
                if let Some(ids) = fields.get_mut("id") {
                    for id in ids {
                        id.value = Some(saved_id.clone());
                    }
                }
            }
        }
    }
    get_local_id(&atom).map_err(|error| (error, "invalid local Feed identity".into()))?;
    Ok(atom)
}

/// The storage library groups extensions by prefix and does not resolve local
/// namespace declarations. Normalize Xaga element names at the XML boundary so
/// prefix aliases and shadowing cannot change ownership or overwrite foreign fields.
fn normalize_local_namespaces(xml: &str) -> Result<(String, Option<String>), (String, String)> {
    let mut position = None;
    normalize_local_namespaces_at(xml, &mut position).map_err(|error| {
        let diagnostic = match position {
            Some(byte) => format!("invalid Atom XML at normalized byte {byte}"),
            None => "invalid Atom XML or local namespace data".into(),
        };
        (error, diagnostic)
    })
}

fn normalize_local_namespaces_at(
    xml: &str,
    position: &mut Option<u64>,
) -> Result<(String, Option<String>), String> {
    use quick_xml::{Writer, events::Event, name::ResolveResult, reader::NsReader};
    use std::collections::BTreeMap;
    const ATOM_NAMESPACE: &[u8] = b"http://www.w3.org/2005/Atom";
    // NsReader exposes raw namespace attribute bytes, including character references.
    let decode_namespace = |namespace: &[u8]| -> Result<String, String> {
        let namespace = std::str::from_utf8(namespace).map_err(|e| e.to_string())?;
        Ok(quick_xml::escape::unescape(namespace)
            .map_err(|e| e.to_string())?
            .into_owned())
    };
    let mut declarations = BTreeMap::<String, HashSet<String>>::new();
    let mut used = BTreeMap::<String, String>::new();
    let mut scan = NsReader::from_str(xml);
    loop {
        let (namespace, event) = match scan.read_resolved_event() {
            Ok(event) => event,
            Err(error) => {
                *position = Some(scan.error_position());
                return Err(error.to_string());
            }
        };
        if matches!(namespace, ResolveResult::Unknown(_)) {
            return Err("unbound XML namespace prefix".into());
        }
        if let Event::Start(element) | Event::Empty(element) = &event {
            if let ResolveResult::Bound(namespace) = namespace {
                let namespace = decode_namespace(namespace.as_ref())?;
                if namespace.as_bytes() != ATOM_NAMESPACE {
                    let name = element.name();
                    let prefix = name
                        .prefix()
                        .map(|p| String::from_utf8_lossy(p.as_ref()).into_owned())
                        .unwrap_or_else(|| "ext".into());
                    used.entry(namespace).or_insert(prefix);
                }
            }
            for attr in element.attributes() {
                let attr = attr.map_err(|e| e.to_string())?;
                if let Some(prefix) = attr.key.as_ref().strip_prefix(b"xmlns:") {
                    declarations
                        .entry(String::from_utf8_lossy(prefix).into_owned())
                        .or_default()
                        .insert(
                            attr.decode_and_unescape_value(scan.decoder())
                                .map_err(|e| e.to_string())?
                                .into_owned(),
                        );
                }
            }
        }
        if matches!(event, Event::Eof) {
            break;
        }
    }
    used.insert(XAGA_NAMESPACE.into(), "xaga".into());
    let mut prefixes = BTreeMap::<String, String>::new();
    for (uri, mut prefix) in used {
        while declarations
            .get(&prefix)
            .is_some_and(|uris| uris.iter().any(|other| other != &uri))
            || prefixes.values().any(|existing| existing == &prefix)
        {
            prefix.push('_');
        }
        prefixes.insert(uri, prefix);
    }
    let mut reader = NsReader::from_str(xml);
    let mut writer = Writer::new(Vec::new());
    let mut depth = 0usize;
    let mut extension_depth = None;
    let mut in_entry = false;
    let mut ids = 0usize;
    let mut reading_id = false;
    let mut saved_id: Option<String> = None;
    loop {
        let (ns, event) = match reader.read_resolved_event() {
            Ok(event) => event,
            Err(error) => {
                *position = Some(reader.error_position());
                return Err(error.to_string());
            }
        };
        let uri = match ns {
            ResolveResult::Bound(n) => Some(decode_namespace(n.as_ref())?),
            _ => None,
        };
        let owned = uri.as_deref() == Some(XAGA_NAMESPACE);
        let empty = matches!(event, Event::Empty(_));
        let event = match event {
            Event::Start(element) | Event::Empty(element) => {
                if reading_id {
                    return Err("local Feed identity must contain only text".into());
                }
                if depth == 1 && !empty {
                    in_entry = element.local_name().as_ref() == b"entry"
                        && uri
                            .as_deref()
                            .is_none_or(|uri| uri.as_bytes() == ATOM_NAMESPACE);
                }
                let starts_extension = (depth == 1
                    && uri
                        .as_deref()
                        .is_some_and(|uri| uri.as_bytes() != ATOM_NAMESPACE))
                    || (depth == 2 && in_entry && owned);
                if starts_extension && !empty {
                    extension_depth = Some(depth);
                }
                if owned && depth == 1 && element.local_name().as_ref() == b"id" {
                    ids += 1;
                    if ids > 1 || empty {
                        return Err("invalid or duplicate local Feed identity".into());
                    }
                    reading_id = true;
                    saved_id = Some(String::new());
                }
                let mut element = element.into_owned();
                if starts_extension || extension_depth.is_some() {
                    // Resolved element names now use root declarations. The storage
                    // parser otherwise turns xmlns declarations into ordinary attributes.
                    let attributes = element
                        .attributes()
                        .map(|attribute| {
                            let attribute = attribute.map_err(|e| e.to_string())?;
                            Ok((
                                attribute.key.as_ref().to_vec(),
                                attribute.value.into_owned(),
                            ))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    element.clear_attributes();
                    for (key, value) in &attributes {
                        if key != b"xmlns" && !key.starts_with(b"xmlns:") {
                            element.push_attribute((key.as_slice(), value.as_slice()));
                        }
                    }
                    if let Some(prefix) = uri.as_ref().and_then(|uri| prefixes.get(uri)) {
                        let name = format!(
                            "{prefix}:{}",
                            String::from_utf8_lossy(element.local_name().as_ref())
                        );
                        element.set_name(name.as_bytes());
                    }
                }
                if depth == 0 {
                    for (uri, prefix) in &prefixes {
                        let attr = format!("xmlns:{prefix}");
                        if !element
                            .attributes()
                            .any(|a| a.is_ok_and(|a| a.key.as_ref() == attr.as_bytes()))
                        {
                            // The string attribute API escapes values; the byte API does not.
                            element.push_attribute((attr.as_str(), uri.as_str()));
                        }
                    }
                }
                if empty {
                    Event::Empty(element)
                } else {
                    depth += 1;
                    Event::Start(element)
                }
            }
            Event::End(element) => {
                depth = depth.saturating_sub(1);
                let event = if extension_depth.is_some() {
                    if let Some(prefix) = uri.as_ref().and_then(|uri| prefixes.get(uri)) {
                        Event::End(quick_xml::events::BytesEnd::new(format!(
                            "{prefix}:{}",
                            String::from_utf8_lossy(element.local_name().as_ref())
                        )))
                    } else {
                        Event::End(element.into_owned())
                    }
                } else {
                    Event::End(element.into_owned())
                };
                if extension_depth == Some(depth) {
                    extension_depth = None;
                }
                if depth == 1 {
                    in_entry = false;
                    reading_id = false;
                }
                event
            }
            Event::Text(text) if reading_id => {
                saved_id
                    .as_mut()
                    .expect("identity element")
                    .push_str(&text.unescape().map_err(|e| e.to_string())?);
                Event::Text(text.into_owned())
            }
            Event::CData(text) if reading_id => {
                saved_id
                    .as_mut()
                    .expect("identity element")
                    .push_str(std::str::from_utf8(text.as_ref()).map_err(|e| e.to_string())?);
                Event::CData(text.into_owned())
            }
            Event::Eof => break,
            event => event.into_owned(),
        };
        writer.write_event(event).map_err(|e| e.to_string())?;
    }
    Ok((
        String::from_utf8(writer.into_inner()).map_err(|e| e.to_string())?,
        saved_id,
    ))
}

/// Parse a freshly-fetched feed (any format) via `atom_parser`.
/// `feed_rs` never leaves this module; callers hand `apply_incoming` the raw XML.
fn parse_incoming_atom(xml: &str) -> Result<IncomingAtom, String> {
    let sanitized = fix_bare_ampersands(xml);
    atom_parser::parser::parse(sanitized.as_bytes()).map_err(|e| e.to_string())
}

/// Escape bare `&` characters in XML that are not part of a valid entity or character reference.
/// Skips `<![CDATA[...]]>` sections so their content is never modified.
/// This makes lenient parsing of feeds from publishers who forget to encode `&` in URLs.
fn fix_bare_ampersands(xml: &str) -> String {
    let mut result = String::with_capacity(xml.len() + 64);
    let mut rest = xml;

    // Fast path: no CDATA sections — avoids rescanning the whole string for
    // "<![CDATA[" on every `&`, which is O(n×k) for files with many entities.
    if !xml.contains("<![CDATA[") {
        loop {
            match rest.find('&') {
                None => {
                    result.push_str(rest);
                    break;
                }
                Some(a) => {
                    result.push_str(&rest[..a]);
                    let after = &rest[a + 1..];
                    let is_valid_ref = after.starts_with("amp;")
                        || after.starts_with("lt;")
                        || after.starts_with("gt;")
                        || after.starts_with("apos;")
                        || after.starts_with("quot;")
                        || after.starts_with('#');
                    if is_valid_ref {
                        result.push('&');
                    } else {
                        result.push_str("&amp;");
                    }
                    rest = after;
                }
            }
        }
        return result;
    }

    // CDATA-aware path for feeds that embed content in CDATA sections.
    loop {
        let amp = rest.find('&');
        let cdata = rest.find("<![CDATA[");

        match (amp, cdata) {
            (None, _) => {
                result.push_str(rest);
                break;
            }
            (Some(a), Some(c)) if c < a => {
                // CDATA section starts before the next `&` — copy it through verbatim.
                result.push_str(&rest[..c]);
                rest = &rest[c..];
                if let Some(end) = rest.find("]]>") {
                    result.push_str(&rest[..end + 3]);
                    rest = &rest[end + 3..];
                } else {
                    // Unclosed CDATA; copy remainder as-is.
                    result.push_str(rest);
                    break;
                }
            }
            (Some(a), _) => {
                result.push_str(&rest[..a]);
                let after = &rest[a + 1..];
                let is_valid_ref = after.starts_with("amp;")
                    || after.starts_with("lt;")
                    || after.starts_with("gt;")
                    || after.starts_with("apos;")
                    || after.starts_with("quot;")
                    || after.starts_with('#');
                if is_valid_ref {
                    result.push('&');
                } else {
                    result.push_str("&amp;");
                }
                rest = after;
            }
        }
    }

    result
}

fn to_fixed(dt: DateTime<Utc>) -> DateTime<FixedOffset> {
    dt.with_timezone(&FixedOffset::east_opt(0).unwrap())
}

fn now_fixed() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&FixedOffset::east_opt(0).unwrap())
}

// ── Atom → raw (serialize) ─────────────────────────────────────────────────────

/// Serialize an `Atom` to its `.atom` XML bytes in memory. `atom_synidcation::feed::Feed.write_to`
/// does *not* write anything to the disc. It merely "writes" them in memory.
pub(crate) fn atom_to_xml(feed: &Atom) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    // atom_syndication writes namespace attribute values verbatim. Keep decoded
    // URIs in memory for ownership checks, encoding only the serialization copy.
    if feed
        .namespaces
        .values()
        .any(|uri| uri.contains(['&', '<', '>', '\"', '\'']))
    {
        let mut encoded = feed.clone();
        for uri in encoded.namespaces.values_mut() {
            *uri = quick_xml::escape::escape(uri.as_str()).into_owned();
        }
        encoded.write_to(&mut buf).map_err(|e| e.to_string())?;
    } else {
        feed.write_to(&mut buf).map_err(|e| e.to_string())?;
    }
    Ok(buf)
}

// ── construction & mutation ────────────────────────────────────────────────────

/// Creates an empty `.atom` file object for `feed`. `feed.url` is stored as
/// `<link rel="self">`.
///
/// Use this for creating a new feed (`add_feed`).
///
/// WARNING: Writing an existing feed through here would erase its entries.
///
/// To update an existing feed (refresh/favorite/rename): load the stored `.atom`
/// with `parse_atom`, change it, write it back. `refresh_feed` gets new
/// entries by fetching the self-link URL.
pub(crate) fn feed_to_atom(feed: &Feed) -> Atom {
    let mut self_link = atom_persistence::Link::default();
    self_link.set_href(feed.url.clone());
    self_link.set_rel("self");

    let mut atom = Atom::default();
    atom.set_id(feed.id.clone());
    set_local_id(&mut atom, &feed.id);
    atom.set_updated(now_fixed());
    atom.set_links(vec![self_link]);
    if !feed.title.is_empty() {
        set_title(&mut atom, &feed.title);
    }

    atom
}

/// Set the feed's `<title>`.
pub(crate) fn set_title(feed: &mut Atom, title: &str) {
    feed.set_title(atom_persistence::Text::plain(title));
}

/// Apply a freshly-fetched raw feed onto `existing`: parse it (`atom_parser `), take its `<id>` (or
/// `fallback_id` when absent), merge in new entries (duplicates skipped, all sorted newest-first),
/// replace the description, and refresh `<updated>`. Returns the newly-added entries as `AtomEntry`s (storage form — the
/// caller converts to domain `Entry` only where it needs to). The parse error is returned as a `String`.
///
/// Security-critical: every Feed response enters here, and is untrusted. Each value taken from it
/// must pass through `feed_sanitizer` before it is set on `atom`.
pub(crate) fn apply_incoming_xml(
    atom: &mut Atom,
    incoming_raw: &str,
    fallback_id: &str,
) -> Result<Vec<AtomEntry>, String> {
    let incoming_atom: IncomingAtom = parse_incoming_atom(incoming_raw)?;

    let feed_id = strip_text(&incoming_atom.id);
    atom.set_id(if feed_id.is_empty() {
        fallback_id.to_string()
    } else {
        feed_id
    });

    if atom.title().value.is_empty() {
        let fallback = self_link_url(atom)
            .map(|u| normalize_url(&u).unwrap_or(u))
            .unwrap_or_default();

        atom.set_title(atom_persistence::Text::plain(incoming_title(
            &incoming_atom.title,
            &fallback,
        )));
    }

    atom.set_subtitle(incoming_description(&incoming_atom.description));

    let prefix = local_namespace_prefix(atom);
    let new_entries: Vec<AtomEntry> = incoming_atom
        .entries
        .iter()
        .map(|entry| to_atom_entry(entry, &incoming_atom.feed_type, &prefix))
        .collect();
    let added = merge_entries(atom, new_entries);
    let publisher_updated = match incoming_atom.feed_type {
        atom_parser::model::FeedType::Atom => incoming_atom.updated,
        _ => incoming_atom.published,
    };
    set_local_field(
        atom,
        "publisher_updated",
        if publisher_updated.is_some() {
            "true"
        } else {
            "false"
        },
    );
    atom.set_updated(publisher_updated.map_or_else(now_fixed, to_fixed));

    Ok(added)
}

// ── reads ──────────────────────────────────────────────────────────────────────

pub(crate) fn self_link_url(feed: &Atom) -> Option<String> {
    feed.links()
        .iter()
        .find(|l| l.rel() == "self")
        .map(|l| repair_escaped_ampersands(l.href()))
}

/// Earlier versions encoded the feed address twice before saving, so a file can
/// hold `&amp;` where the address has `&`. No feed address contains the text
/// `&amp;`, so restoring it lets the feed be refreshed and removed by its address.
fn repair_escaped_ampersands(url: &str) -> String {
    url.replace("&amp;", "&")
}

/// Replace the fetch address when re-adding an existing feed under the same ID.
pub(crate) fn set_self_link_url(feed: &mut Atom, url: &str) {
    let mut links = feed.links().to_vec();
    links.retain(|link| link.rel() != "self");
    let mut link = atom_persistence::Link::default();
    link.set_rel("self");
    link.set_href(url);
    links.push(link);
    feed.set_links(links);
}

/// Local entry field set when Empty Trash permanently deleted the article.
fn entry_is_deleted(feed: &Atom, entry: &AtomEntry) -> bool {
    local_entry_fields(feed, entry, "deleted").any(|field| field.value.as_deref() == Some("true"))
}

fn mark_deleted(entry: &mut AtomEntry, prefix: &str) {
    set_local_entry_field(entry, prefix, "deleted", "true");
}

// How a saved entry's times map to `Entry` (`docs/architecture/runtime/entry_timestamps.md`):
//
//   `Entry` field   saved `.atom` entry       holds
//   `updated_at`    `<updated>`               the update time the publisher stated;
//                                             the epoch when it stated none
//   `published_at`  `<published>`             the publication time the publisher
//                                             stated; absent when it stated none
//   `created_at`    `<xaga:created>`          the time Xaga first saw the entry
//
// `<updated>` and `<published>` are Atom's own elements and hold only the
// publisher's statements. The persisted name is `created`, and the code name is
// `created_at`.

/// Local entry field holding the time Xaga first saw the entry. It is the
/// entry's `created_at`.
const CREATED: &str = "created";

/// The time Atom entries record when the publisher stated none: the Unix epoch,
/// which `atom_syndication` also reads for an `<updated>` element it does not find.
fn no_time() -> DateTime<FixedOffset> {
    DateTime::UNIX_EPOCH.with_timezone(&FixedOffset::east_opt(0).unwrap())
}

/// The time Xaga first saw a saved entry. An absent or unparseable field means
/// no time.
fn entry_created_at(feed: &Atom, entry: &AtomEntry) -> DateTime<FixedOffset> {
    local_entry_fields(feed, entry, CREATED)
        .find_map(|field| DateTime::parse_from_rfc3339(field.value.as_deref()?).ok())
        .unwrap_or_else(no_time)
}

fn local_entry_fields<'a>(
    feed: &'a Atom,
    entry: &'a AtomEntry,
    name: &'a str,
) -> impl Iterator<Item = &'a atom_persistence::extension::Extension> {
    entry
        .extensions()
        .iter()
        .filter(|(prefix, _)| {
            feed.namespaces
                .get(*prefix)
                .is_some_and(|uri| uri == XAGA_NAMESPACE)
        })
        .flat_map(move |(_, fields)| fields.get(name).into_iter().flatten())
}

fn set_local_entry_field(entry: &mut AtomEntry, prefix: &str, name: &str, value: &str) {
    let field = atom_persistence::extension::Extension {
        name: format!("{prefix}:{name}"),
        value: Some(value.into()),
        ..Default::default()
    };
    entry
        .extensions
        .entry(prefix.to_owned())
        .or_default()
        .insert(name.into(), vec![field]);
}

pub(crate) fn deleted_urls(feed: &Atom) -> HashSet<String> {
    feed.entries()
        .iter()
        .filter(|entry| entry_is_deleted(feed, entry))
        .filter_map(|entry| normalize_url(entry_url(entry)).ok())
        .collect()
}

pub(crate) fn mark_articles_deleted(feed: &mut Atom, urls: &HashSet<String>) -> bool {
    let matches =
        |entry: &AtomEntry| normalize_url(entry_url(entry)).is_ok_and(|url| urls.contains(&url));
    if !feed
        .entries()
        .iter()
        .any(|entry| matches(entry) && !entry_is_deleted(feed, entry))
    {
        return false;
    }
    let prefix = local_namespace_prefix(feed);
    for entry in feed.entries.iter_mut().filter(|entry| matches(entry)) {
        mark_deleted(entry, &prefix);
    }
    true
}

pub(crate) fn preserve_deleted_entries(saved: &Atom, replacement: &mut Atom) {
    let urls = deleted_urls(saved);
    if urls.is_empty() {
        return;
    }
    let prefix = local_namespace_prefix(replacement);
    let mut represented = HashSet::new();
    for entry in &mut replacement.entries {
        if let Ok(url) = normalize_url(entry_url(entry))
            && urls.contains(&url)
        {
            mark_deleted(entry, &prefix);
            represented.insert(entry.id().to_owned());
        }
    }
    for entry in saved
        .entries()
        .iter()
        .filter(|entry| entry_is_deleted(saved, entry))
    {
        if represented.insert(entry.id().to_owned()) {
            let mut entry = entry.clone();
            mark_deleted(&mut entry, &prefix);
            replacement.entries.push(entry);
        }
    }
    sort_newest_first(replacement);
}

/// Orders the feed's entries newest first by the date of each entry.
fn sort_newest_first(feed: &mut Atom) {
    let mut entries = std::mem::take(&mut feed.entries);
    entries.sort_by_cached_key(|entry| std::cmp::Reverse(entry_date(feed, entry)));
    feed.entries = entries;
}

/// The date of a saved entry, as `docs/architecture/runtime/entry_timestamps.md` defines it.
fn entry_date(feed: &Atom, entry: &AtomEntry) -> Option<DateTime<Utc>> {
    atom_to_entry(feed, entry).effective_at()
}

fn active_entries(feed: &Atom) -> impl Iterator<Item = &AtomEntry> {
    feed.entries()
        .iter()
        .filter(|entry| !entry_is_deleted(feed, entry))
}

/// The membership entry-ids of a feed, in document order.
pub(crate) fn entry_ids(feed: &Atom) -> Vec<String> {
    active_entries(feed)
        .map(|entry| entry_article_id(entry_url(entry)))
        .collect()
}

/// The usable author names the feed saved for the article `id`, in source order.
/// `None` when no active entry of the feed is that article.
pub(crate) fn entry_author_names(feed: &Atom, id: &str) -> Option<Vec<String>> {
    let entry = active_entries(feed).find(|entry| entry_article_id(entry_url(entry)) == id)?;
    Some(entry.authors().iter().filter_map(author_name).collect())
}

/// The name `feed-rs` gives an RSS 2.0 item's `<author>`, which holds an email
/// address with an optional display name and so sets only the email slot.
const RSS_AUTHOR_PLACEHOLDER: &str = "author";

/// The name to show for a saved author. Email addresses and the parser's
/// placeholder are not names.
fn author_name(person: &atom_persistence::Person) -> Option<String> {
    let name = person.name().trim();
    match person.email().map(str::trim) {
        Some(email) if name == RSS_AUTHOR_PLACEHOLDER => display_name(email),
        _ => (!name.is_empty()).then(|| name.to_owned()),
    }
}

/// The display name in an RSS `author` value such as `jane@example.org (Jane Doe)`
/// or `Jane Doe <jane@example.org>`. A bare email address has none.
fn display_name(value: &str) -> Option<String> {
    let name = if let Some((_, rest)) = value.split_once('(') {
        rest.rsplit_once(')')?.0
    } else if let Some((name, _)) = value.split_once('<') {
        name
    } else if value.contains('@') {
        return None;
    } else {
        value
    };
    let name = name.trim().trim_matches('"').trim();
    (!name.is_empty() && !name.contains('@')).then(|| name.to_owned())
}

/// The feed's active entries as list rows, in document order. They are unread,
/// not a favorite and uncolored: the saved Atom carries no reading state.
pub(crate) fn unread_entries(feed: &Atom) -> Vec<Entry> {
    active_entries(feed)
        .map(|entry| Entry {
            is_unread: true,
            ..atom_to_entry(feed, entry)
        })
        .collect()
}

/// How many of the feed's active entries are articles in `ids`.
pub(crate) fn count_feed_entries_in(feed: &Atom, ids: &HashSet<String>) -> usize {
    active_entries(feed)
        .filter(|entry| ids.contains(&entry_article_id(entry_url(entry))))
        .count()
}

fn entry_url(entry: &AtomEntry) -> &str {
    entry
        .links()
        .iter()
        .find(|link| link.rel() == "alternate")
        .or_else(|| entry.links().first())
        .map(|link| link.href())
        .unwrap_or("")
}

fn entry_article_id(url: &str) -> String {
    match normalize_url(url) {
        Ok(normalized) => url_hash12(&normalized),
        Err(_) => url_hash12(url),
    }
}

pub(crate) fn atom_to_feed(
    id: &str,
    feed: &Atom,
    unread_count: usize,
    saved_count: usize,
    created_at: String,
) -> Feed {
    Feed {
        id: get_local_id(feed)
            .expect("validated local Feed identity")
            .unwrap_or(id)
            .to_owned(),
        article_view: feed_article_view(feed),
        url: self_link_url(feed).unwrap_or_default(),
        title: feed.title().value.clone(),
        summary: feed
            .subtitle()
            .map(|s| s.value.clone())
            .filter(|summary| !summary.is_empty()),
        entry_count: active_entries(feed).count(),
        unread_count,
        saved_count,
        count_pending: false,
        created_at,
        updated_at: local_fields(feed, "publisher_updated")
            .any(|field| field.value.as_deref() == Some("true"))
            .then(|| feed.updated().to_rfc3339()),
        is_favorite: false,
        members: vec![],
        member_ids: Default::default(),
        file: Default::default(),
    }
}

pub(crate) fn atom_to_entry(feed: &Atom, e: &AtomEntry) -> Entry {
    let title = e.title().value.clone();
    // `<updated>` is the update time the publisher stated, and the epoch when it
    // stated none. `created_at` is the time Xaga first saw the entry.
    let updated_at = (*e.updated() != no_time()).then(|| e.updated().to_rfc3339());
    let first_seen = entry_created_at(feed, e).to_rfc3339();

    let url = entry_url(e);
    let summary = e.summary().map(|s| s.value.clone());
    let published_at = e.published().map(|d| d.to_rfc3339());

    Entry {
        resource_reference: Default::default(),
        imported_at: Default::default(),
        tag_ids: Default::default(),
        is_trashed: false,
        has_comment: Default::default(),
        has_annotations: Default::default(),
        tags: crate::domain::TagValues::Unknown,
        id: entry_article_id(url),
        url: url.to_owned(),
        title,
        created_at: first_seen,
        published_at,
        updated_at,
        summary,
        is_unread: false,
        is_favorite: false,
        color: None,
    }
}

// ── atom_parser  → Atom (internal merge helpers) ────────────────────────────────────

/// The publisher's title without its markup, or `fallback` when it has no text.
fn incoming_title(title: &Option<atom_parser::model::Text>, fallback: &str) -> String {
    title
        .as_ref()
        .map(|t| strip_to_text(&t.content))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

/// The publisher's description without its markup, or `None` when it has no text. Every
/// format can carry HTML here, including those that declare plain text.
fn incoming_description(
    description: &Option<atom_parser::model::Text>,
) -> Option<atom_persistence::Text> {
    let text = strip_to_text(&description.as_ref()?.content);
    (!text.is_empty()).then(|| atom_persistence::Text::plain(text))
}

/// Normalise every HTTP(S) link `href` on an entry in-place.
/// Falls back to the raw href when `normalize_url` rejects the URL. `normalize_url`
/// percent-encodes hidden characters, so only the raw href can still hold them.
/// Used as a shared helper by `to_atom_entry`.
fn normalize_entry_links(entry: &mut AtomEntry) {
    let links: Vec<atom_persistence::Link> = entry
        .links()
        .iter()
        .map(|l| {
            let mut link = l.clone();
            let raw = if let Ok(norm) = normalize_url(l.href()) {
                norm
            } else {
                l.href().to_string()
            };
            link.set_href(strip_text(&raw));
            link
        })
        .collect();
    entry.set_links(links);
}

fn to_atom_person(src: &atom_parser::model::Person) -> atom_persistence::Person {
    let mut person = atom_persistence::Person::default();
    person.set_name(strip_text(&src.name));
    if let Some(email) = &src.email {
        person.set_email(strip_text(email));
    }
    if let Some(uri) = &src.uri {
        person.set_uri(strip_text(uri));
    }
    person
}

/// Converts a parsed item into its saved form. The saved `<updated>` is the update
/// time the publisher stated, taken from the item only for the formats whose
/// items carry one: `feed-rs` copies an RSS channel's `<lastBuildDate>` onto every
/// item, and that date is not a statement about the item. The entry's
/// `created` extension is the time Xaga first saw it.
fn to_atom_entry(
    src: &atom_parser::model::Entry,
    feed_type: &atom_parser::model::FeedType,
    prefix: &str,
) -> AtomEntry {
    // Derive a stable id: use the upstream id when present, otherwise hash the
    // first link href so the id is persisted and stays consistent across refreshes.
    let first_link_href = src.links.first().map(|l| l.href.as_str()).unwrap_or("");
    let entry_id = feed_entry_id(&strip_text(&src.id), first_link_href);
    let title = incoming_title(&src.title, &strip_to_text(&src.id));

    let mut entry = AtomEntry::default();
    entry.set_id(entry_id);
    entry.set_title(atom_persistence::Text::plain(title));
    let stated_update = match feed_type {
        atom_parser::model::FeedType::Atom | atom_parser::model::FeedType::JSON => src.updated,
        atom_parser::model::FeedType::RSS0
        | atom_parser::model::FeedType::RSS1
        | atom_parser::model::FeedType::RSS2 => None,
    };
    entry.set_updated(stated_update.map_or_else(no_time, to_fixed));
    set_local_entry_field(&mut entry, prefix, CREATED, &now_fixed().to_rfc3339());
    if let Some(pub_date) = src.published {
        entry.set_published(to_fixed(pub_date));
    }
    entry.set_authors(src.authors.iter().map(to_atom_person).collect::<Vec<_>>());
    entry.set_links(
        src.links
            .iter()
            .map(|l| {
                let mut link = atom_persistence::Link::default();
                link.set_href(l.href.clone());
                link.set_rel(
                    l.rel
                        .as_deref()
                        .map_or_else(|| "alternate".to_string(), strip_text),
                );
                link
            })
            .collect::<Vec<_>>(),
    );
    if let Some(summary) = &src.summary {
        entry.set_summary(atom_persistence::Text::plain(strip_html(&summary.content)));
    }
    if let Some(content) = &src.content {
        if let Some(body) = &content.body {
            let mut c = atom_persistence::Content::default();
            c.set_value(strip_html(body));
            c.set_content_type("html".to_string());
            entry.set_content(c);
        }
    }
    normalize_entry_links(&mut entry);
    entry
}

/// Append entries from `new_entries` that are not already in `feed` (matched by id).
/// Sorts all entries newest-first after merging.
/// Returns the entries that were actually added.
///
/// Membership is append-only: the `.atom` file is allowed to grow indefinitely.
/// The growth rate is capped by the payload size (`feed_max_body_bytes`,
/// default 10 MiB per feed per fetch) and by the frequency of user-initiated
/// refresh — no timer or scheduler refreshes feeds, so a hostile feed emitting
/// endless unique entries grows only as fast as the user chooses to refresh
/// it, and deleting the feed stops the growth (assessed 2026-07-02, not a
/// security gap). That assessment rests on refresh being user-initiated,
/// which is not incidental: Xaga is a PKM (see README.md), not a
/// latest-news engagement product, and automatic/background refresh is
/// contrary to that identity — there is no plan to add it. Should that
/// premise somehow change, this assessment is void and unbounded `.atom`
/// growth becomes a security risk.
fn merge_entries(feed: &mut Atom, new_entries: Vec<AtomEntry>) -> Vec<AtomEntry> {
    // Identifiers saved before Feed data was stripped can hold characters that the
    // incoming ones no longer have.
    let existing_ids: HashSet<String> = feed.entries().iter().map(|e| strip_text(e.id())).collect();

    let deleted_urls = deleted_urls(feed);

    let to_add: Vec<_> = new_entries
        .into_iter()
        .filter(|entry| !existing_ids.contains(entry.id()))
        .filter(|entry| {
            normalize_url(entry_url(entry)).map_or(true, |url| !deleted_urls.contains(&url))
        })
        .collect();

    if !to_add.is_empty() {
        feed.entries.extend(to_add.clone());
        sort_newest_first(feed);
    }

    to_add
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_url_with_ampersands_reads_back_unchanged_in_memory_and_after_saving() {
        let url = "https://www.example.com/feeds?keyword=headlines&channel=news&type=news";
        let feed = Feed {
            article_view: None,
            id: "feed".into(),
            url: url.into(),
            title: String::new(),
            created_at: String::new(),
            updated_at: None,
            summary: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
            member_ids: Default::default(),
            file: Default::default(),
        };
        let atom = feed_to_atom(&feed);
        assert_eq!(atom_to_feed("feed", &atom, 0, 0, String::new()).url, url);
        let saved = atom_to_xml(&atom).unwrap();
        let reopened = parse_atom(std::str::from_utf8(&saved).unwrap()).unwrap();
        assert_eq!(
            atom_to_feed("feed", &reopened, 0, 0, String::new()).url,
            url
        );
    }

    #[test]
    fn feed_url_saved_with_doubly_encoded_ampersands_is_repaired_on_read() {
        let saved = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>Feed</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <link rel="self" href="https://example.com/feed?a=1&amp;amp;b=2"/></feed>"#;
        let atom = parse_atom(saved).unwrap();
        assert_eq!(
            self_link_url(&atom).as_deref(),
            Some("https://example.com/feed?a=1&b=2")
        );
    }

    #[test]
    fn feed_deletion_survives_round_trip_and_changed_upstream_id() {
        let saved = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <id>feed</id><title>Feed</title><updated>2026-01-01T00:00:00Z</updated>
            <entry>
                <id>old-id</id><title>Deleted</title><updated>2026-01-01T00:00:00Z</updated>
                <link href="https://example.org/article"/>
                <storage:deleted xmlns:storage="urn:xaga:atom">true</storage:deleted>
            </entry>
        </feed>"#;
        let incoming = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <id>feed</id><title>Feed</title><updated>2026-01-02T00:00:00Z</updated>
            <entry>
                <id>new-id</id><title>Deleted</title><updated>2026-01-02T00:00:00Z</updated>
                <link href="https://EXAMPLE.org/article"/>
            </entry>
        </feed>"#;

        let atom = parse_atom(saved).unwrap();
        let serialized = atom_to_xml(&atom).unwrap();
        let mut reopened = parse_atom(std::str::from_utf8(&serialized).unwrap()).unwrap();
        let added = apply_incoming_xml(&mut reopened, incoming, "feed").unwrap();
        assert!(added.is_empty());
        assert_eq!(reopened.entries()[0].id(), "old-id");
        assert!(entry_ids(&reopened).is_empty());
        assert_eq!(
            atom_to_feed("feed", &reopened, 0, 0, String::new()).entry_count,
            0
        );
        let unread = HashSet::from([entry_article_id("https://example.org/article")]);
        assert_eq!(count_feed_entries_in(&reopened, &unread), 0);

        let mut other_feed = Atom::default();
        let added = apply_incoming_xml(&mut other_feed, incoming, "other").unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(entry_ids(&other_feed).len(), 1);
        preserve_deleted_entries(&reopened, &mut other_feed);
        assert!(entry_ids(&other_feed).is_empty());
        assert!(
            other_feed
                .entries()
                .iter()
                .any(|entry| entry.id() == "old-id")
        );
    }

    // ── Description ──────────────────────────────────────────────────────────

    /// The description after `atom` is written to its file and read back.
    fn saved_description(atom: &Atom) -> Option<String> {
        let xml = String::from_utf8(atom_to_xml(atom).unwrap()).unwrap();
        atom_to_feed("feed", &parse_atom(&xml).unwrap(), 0, 0, String::new()).summary
    }

    fn rss_described(description: &str) -> String {
        format!(
            r#"<rss version="2.0"><channel><title>Feed</title>
            <link>https://example.test/</link>{description}</channel></rss>"#
        )
    }

    #[test]
    fn every_feed_format_saves_its_description_without_tags_and_with_its_escaping() {
        let expected = Some("Q&amp;A for &lt;curious&gt; readers Weekly".to_owned());
        for incoming in [
            rss_described(
                "<description><![CDATA[<p>Q&amp;A for &lt;curious&gt; <b>read</b>ers</p><p>Weekly</p>]]></description>",
            ),
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
                xmlns="http://purl.org/rss/1.0/"><channel rdf:about="https://example.test/">
                <title>Feed</title><link>https://example.test/</link>
                <description>&lt;p&gt;Q&amp;amp;A for &amp;lt;curious&amp;gt; readers&lt;/p&gt;Weekly</description>
                </channel></rdf:RDF>"#
                .into(),
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
                <updated>2026-12-12T18:30:00Z</updated>
                <subtitle type="html">&lt;p&gt;Q&amp;amp;A for &amp;lt;curious&amp;gt; readers&lt;/p&gt;Weekly</subtitle>
                </feed>"#
                .into(),
            r#"{"version":"https://jsonfeed.org/version/1.1","title":"Feed","items":[],
                "description":"<p>Q&amp;A for &lt;curious&gt; readers</p>Weekly"}"#
                .into(),
        ] {
            assert_eq!(saved_description(&refreshed(&incoming)), expected, "{incoming}");
        }
    }

    #[test]
    fn a_refresh_adds_replaces_and_clears_the_description() {
        let mut atom = refreshed(&rss_described(""));
        assert_eq!(saved_description(&atom), None);

        for (incoming, expected) in [
            ("<description>First</description>", Some("First")),
            ("<description>Second</description>", Some("Second")),
            ("", None),
            ("<description>Third</description>", Some("Third")),
            ("<description>&lt;br&gt;</description>", None),
        ] {
            refresh(&mut atom, &rss_described(incoming));
            assert_eq!(saved_description(&atom).as_deref(), expected);
        }
    }

    // ── Stripping ──────────────────────────────────────────────────────────────

    #[test]
    fn every_value_from_a_feed_is_stripped_before_it_is_saved() {
        let hidden = "&#x202E;&#x200B;";
        let incoming = format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed{hidden}</id>
            <title type="html">Notes on &amp;lt;canvas&amp;gt;{hidden}&lt;script&gt;steal()&lt;/script&gt;</title>
            <subtitle type="html">About &amp;lt;canvas&amp;gt;{hidden}&lt;img src=x onerror=steal()&gt;</subtitle>
            <updated>2026-01-01T00:00:00Z</updated>
            <entry><id>entry{hidden}</id>
              <title type="html">Drawing with &amp;lt;canvas&amp;gt;{hidden}&lt;img src=x onerror=steal()&gt;</title>
              <updated>2026-01-01T00:00:00Z</updated>
              <author><name>Jane{hidden}</name><email>jane{hidden}@x.test</email><uri>https://x.test/{hidden}</uri></author>
              <link rel="alternate{hidden}" href="https://x.test/a"/>
              <link rel="related" href="not an address{hidden}"/>
              <summary type="html">&lt;p onclick="steal()"&gt;Learn{hidden} &lt;b&gt;shapes&lt;/b&gt;&lt;/p&gt;&lt;script&gt;steal()&lt;/script&gt;</summary>
              <content type="html">&lt;p style="x"&gt;Body{hidden}&lt;/p&gt;&lt;form&gt;&lt;input&gt;&lt;/form&gt;</content>
            </entry></feed>"#
        );
        let atom = refreshed(&incoming);
        let saved = String::from_utf8(atom_to_xml(&atom).unwrap()).unwrap();
        for danger in ["\u{202E}", "\u{200B}", "steal", "onclick", "style", "input"] {
            assert!(!saved.contains(danger), "{danger:?} is in {saved}");
        }

        let atom = parse_atom(&saved).unwrap();
        assert_eq!(atom.id(), "feed");
        assert_eq!(atom.title().value, "Notes on &lt;canvas&gt;");
        assert_eq!(saved_description(&atom).unwrap(), "About &lt;canvas&gt;");
        let entry = &atom.entries()[0];
        assert_eq!(entry.id(), "entry");
        assert_eq!(entry.links()[0].rel(), "alternate");
        assert_eq!(entry.links()[1].href(), "not an address");
        let author = &entry.authors()[0];
        assert_eq!(author.name(), "Jane");
        assert_eq!(author.email(), Some("jane@x.test"));
        assert_eq!(author.uri(), Some("https://x.test/"));
        assert_eq!(entry.content().unwrap().value(), Some("<p>Body</p>"));
        // The values that go to the article's `.md` file.
        let article = atom_to_entry(&atom, entry);
        assert_eq!(article.title, "Drawing with &lt;canvas&gt;");
        assert_eq!(article.summary.unwrap(), "<p>Learn <b>shapes</b></p>");
        assert_eq!(article.url, "https://x.test/a");
    }

    #[test]
    fn a_title_with_no_text_left_falls_back_as_a_missing_one_does() {
        let atom = refreshed(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <entry><id>entry</id><title type="html">&lt;img src=x&gt;</title>
            <updated>2026-01-01T00:00:00Z</updated><link href="https://x.test/a"/></entry></feed>"#,
        );
        assert_eq!(atom.entries()[0].title().value, "entry");
    }

    #[test]
    fn a_refresh_finds_an_article_saved_with_hidden_characters_in_its_identifier() {
        let feed = "<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated><entry><id>en\u{200B}try</id><title>E</title>
            <updated>2026-01-01T00:00:00Z</updated><link href=\"https://x.test/a\"/></entry></feed>";
        let mut saved = parse_atom(feed).unwrap();
        assert_eq!(saved.entries()[0].id(), "en\u{200B}try");
        assert!(
            apply_incoming_xml(&mut saved, feed, "f")
                .unwrap()
                .is_empty()
        );
        assert_eq!(saved.entries()[0].id(), "en\u{200B}try");
    }

    // ── Entry dates ────────────────────────────────────────────────────────────
    // `docs/architecture/runtime/entry_timestamps.md` defines the rule these test.

    fn refresh(atom: &mut Atom, incoming: &str) {
        apply_incoming_xml(atom, incoming, "feed").unwrap();
    }

    fn refreshed(incoming: &str) -> Atom {
        let mut atom = Atom::default();
        refresh(&mut atom, incoming);
        atom
    }

    fn at(timestamp: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(timestamp).unwrap().to_utc()
    }

    /// The date of the saved Feed's entry with `title`, as lists display it.
    fn date_of(atom: &Atom, title: &str) -> DateTime<Utc> {
        let rows = unread_entries(atom);
        let row = rows.iter().find(|row| row.title == title).unwrap();
        row.effective_at().unwrap()
    }

    fn titles_in_order(atom: &Atom) -> Vec<String> {
        atom.entries()
            .iter()
            .map(|entry| entry.title().value.clone())
            .collect()
    }

    fn rss(channel_dates: &str) -> String {
        format!(
            r#"<rss version="2.0"><channel><title>Feed</title><link>https://example.test/</link>
            <description>Example</description>{channel_dates}
            <item><guid>a</guid><title>First</title><link>https://example.test/a</link>
              <pubDate>Mon, 01 Jan 2024 10:00:00 GMT</pubDate></item>
            <item><guid>b</guid><title>Second</title><link>https://example.test/b</link>
              <pubDate>Tue, 02 Jan 2024 10:00:00 GMT</pubDate></item>
            </channel></rss>"#
        )
    }

    fn atom_entry(dates: &str) -> String {
        format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-12-12T18:30:00Z</updated>
            <entry><id>e</id><title>Entry</title><link href="https://example.test/e"/>{dates}</entry>
            </feed>"#
        )
    }

    #[test]
    fn rss_items_keep_their_own_publication_date_when_the_channel_has_a_build_date() {
        let feed = refreshed(&rss(
            "<lastBuildDate>Sat, 12 Dec 2026 18:30:00 GMT</lastBuildDate>",
        ));
        assert_eq!(date_of(&feed, "First"), at("2024-01-01T10:00:00Z"));
        assert_eq!(date_of(&feed, "Second"), at("2024-01-02T10:00:00Z"));
        assert!(
            unread_entries(&feed)
                .iter()
                .all(|row| row.updated_at.is_none())
        );
    }

    #[test]
    fn rss_items_keep_their_own_publication_date_without_a_channel_build_date() {
        let feed = refreshed(&rss(""));
        assert_eq!(date_of(&feed, "First"), at("2024-01-01T10:00:00Z"));
        assert_eq!(date_of(&feed, "Second"), at("2024-01-02T10:00:00Z"));
    }

    #[test]
    fn atom_entry_with_an_update_and_a_publication_time_is_dated_by_the_update() {
        let feed = refreshed(&atom_entry(
            "<updated>2024-03-01T10:00:00Z</updated><published>2024-02-01T10:00:00Z</published>",
        ));
        assert_eq!(date_of(&feed, "Entry"), at("2024-03-01T10:00:00Z"));
    }

    #[test]
    fn atom_entry_with_only_a_publication_time_is_dated_by_it() {
        let feed = refreshed(&atom_entry("<published>2024-02-01T10:00:00Z</published>"));
        assert_eq!(date_of(&feed, "Entry"), at("2024-02-01T10:00:00Z"));
    }

    #[test]
    fn an_update_time_that_cannot_be_parsed_counts_as_not_stated() {
        let feed = refreshed(&atom_entry(
            "<updated>2024-03-01T10:00:00</updated><published>2024-02-01T10:00:00Z</published>",
        ));
        assert_eq!(date_of(&feed, "Entry"), at("2024-02-01T10:00:00Z"));
    }

    #[test]
    fn an_entry_with_no_stated_time_is_dated_by_when_xaga_first_saw_it() {
        for dates in ["", "<updated>2024-03-01T10:00:00</updated>"] {
            let before = Utc::now();
            let mut feed = refreshed(&atom_entry(dates));
            let after = Utc::now();
            let first_seen = date_of(&feed, "Entry");
            assert!(before <= first_seen && first_seen <= after, "{dates}");

            // A later refresh does not change it.
            refresh(&mut feed, &atom_entry(dates));
            assert_eq!(date_of(&feed, "Entry"), first_seen, "{dates}");

            // Neither does saving and reading the file.
            let saved =
                parse_atom(&String::from_utf8(atom_to_xml(&feed).unwrap()).unwrap()).unwrap();
            assert_eq!(date_of(&saved, "Entry"), first_seen, "{dates}");
            assert_eq!(unread_entries(&saved)[0].updated_at, None, "{dates}");
        }
    }

    #[test]
    fn rss_1_0_items_are_dated_by_their_date() {
        let feed = refreshed(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
                xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">
              <channel rdf:about="https://example.test/"><title>Feed</title>
                <link>https://example.test/</link><description>Example</description>
                <dc:date>2026-12-12T18:30:00Z</dc:date></channel>
              <item rdf:about="https://example.test/a"><title>First</title>
                <link>https://example.test/a</link><dc:date>2024-01-05T10:00:00Z</dc:date></item>
            </rdf:RDF>"#,
        );
        assert_eq!(date_of(&feed, "First"), at("2024-01-05T10:00:00Z"));
    }

    #[test]
    fn json_feed_items_prefer_their_modified_time_over_their_publication_time() {
        let feed = refreshed(
            r#"{"version":"https://jsonfeed.org/version/1.1","title":"Feed","items":[
                {"id":"1","url":"https://example.test/a","title":"Modified",
                 "content_text":"x","date_published":"2024-01-01T10:00:00Z",
                 "date_modified":"2024-02-01T10:00:00Z"},
                {"id":"2","url":"https://example.test/b","title":"Published",
                 "content_text":"x","date_published":"2024-01-03T10:00:00Z"}]}"#,
        );
        assert_eq!(date_of(&feed, "Modified"), at("2024-02-01T10:00:00Z"));
        assert_eq!(date_of(&feed, "Published"), at("2024-01-03T10:00:00Z"));
    }

    #[test]
    fn a_stated_update_is_saved_as_data_beside_the_time_xaga_first_saw_the_entry() {
        let before = Utc::now();
        let feed = refreshed(&atom_entry(
            "<updated>2024-03-01T10:00:00Z</updated><published>2024-02-01T10:00:00Z</published>",
        ));
        let xml = String::from_utf8(atom_to_xml(&feed).unwrap()).unwrap();
        assert!(xml.contains(r#"xmlns:xaga="urn:xaga:atom""#), "{xml}");
        assert!(xml.contains("<xaga:created>"), "{xml}");
        assert!(
            xml.contains("<updated>2024-03-01T10:00:00+00:00</updated>"),
            "{xml}"
        );
        let saved = parse_atom(&xml).unwrap();

        let row = &unread_entries(&saved)[0];
        assert_eq!(row.updated_at.as_deref(), Some("2024-03-01T10:00:00+00:00"));
        assert_eq!(
            row.published_at.as_deref(),
            Some("2024-02-01T10:00:00+00:00")
        );
        assert!(at(&row.created_at) >= before);
    }

    #[test]
    fn an_entry_saved_with_the_epoch_as_its_update_has_no_stated_update() {
        let saved = parse_atom(
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
            <id>f</id><title>F</title><updated>2026-01-01T00:00:00Z</updated>
            <entry><id>e</id><title>Entry</title><link href="https://example.test/e"/>
              <updated>1970-01-01T00:00:00Z</updated>
              <published>2024-02-01T10:00:00Z</published>
              <xaga:created>2026-02-01T00:00:00Z</xaga:created></entry></feed>"#,
        )
        .unwrap();
        assert_eq!(unread_entries(&saved)[0].updated_at, None);
        assert_eq!(date_of(&saved, "Entry"), at("2024-02-01T10:00:00Z"));
    }

    #[test]
    fn a_first_seen_time_that_cannot_be_parsed_counts_as_no_time() {
        let saved = parse_atom(
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom">
            <id>f</id><title>F</title><updated>2026-01-01T00:00:00Z</updated>
            <entry><id>e</id><title>Entry</title><link href="https://example.test/e"/>
              <updated>1970-01-01T00:00:00Z</updated>
              <xaga:created>last Tuesday</xaga:created></entry></feed>"#,
        )
        .unwrap();
        assert_eq!(unread_entries(&saved)[0].effective_at(), None);
    }

    #[test]
    fn an_entry_saved_with_only_its_updated_time_is_dated_by_it() {
        let saved = parse_atom(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <entry><id>e</id><title>Entry</title><link href="https://example.test/e"/>
              <updated>2024-03-01T10:00:00Z</updated></entry></feed>"#,
        )
        .unwrap();
        assert_eq!(date_of(&saved, "Entry"), at("2024-03-01T10:00:00Z"));
    }

    #[test]
    fn a_feed_lists_entries_newest_first_by_their_dates() {
        // The channel build date is the newest time here and must not order anything.
        let feed = refreshed(&rss(
            "<lastBuildDate>Sat, 12 Dec 2026 18:30:00 GMT</lastBuildDate>",
        ));
        assert_eq!(titles_in_order(&feed), ["Second", "First"]);

        let mut atom = Atom::default();
        refresh(
            &mut atom,
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-12-12T18:30:00Z</updated>
            <entry><id>edited</id><title>Edited</title><link href="https://example.test/1"/>
              <updated>2024-05-01T00:00:00Z</updated><published>2024-01-01T00:00:00Z</published></entry>
            <entry><id>posted</id><title>Posted</title><link href="https://example.test/2"/>
              <published>2024-03-01T00:00:00Z</published></entry>
            <entry><id>older</id><title>Older</title><link href="https://example.test/3"/>
              <updated>2024-02-01T00:00:00Z</updated></entry></feed>"#,
        );
        assert_eq!(titles_in_order(&atom), ["Edited", "Posted", "Older"]);
    }

    fn authors_of(xml_entry: &str) -> Vec<String> {
        let saved = parse_atom(&format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated>
            <entry><id>e</id><title>Entry</title><link href="https://example.test/e"/>
              <updated>2024-03-01T10:00:00Z</updated>{xml_entry}</entry></feed>"#
        ))
        .unwrap();
        entry_author_names(&saved, &entry_article_id("https://example.test/e")).unwrap()
    }

    fn rss_author(email: &str) -> atom_persistence::Person {
        let mut person = atom_persistence::Person::default();
        person.set_name("author");
        person.set_email(email.to_owned());
        person
    }

    #[test]
    fn atom_author_names_keep_source_order() {
        assert_eq!(
            authors_of("<author><name>Jane Doe</name></author><author><name>Roe</name></author>"),
            ["Jane Doe", "Roe"]
        );
        assert!(authors_of("").is_empty());
    }

    #[test]
    fn an_rss_author_shows_only_its_display_name() {
        assert_eq!(
            author_name(&rss_author("jane@example.org (Jane Doe)")),
            Some("Jane Doe".into())
        );
        assert_eq!(
            author_name(&rss_author("Jane Doe <jane@example.org>")),
            Some("Jane Doe".into())
        );
        assert_eq!(author_name(&rss_author("jane@example.org")), None);
        assert_eq!(author_name(&rss_author("<jane@example.org>")), None);
    }

    #[test]
    fn markup_in_an_author_name_stays_text() {
        assert_eq!(
            authors_of("<author><name>&lt;img src=x onerror=alert(1)&gt;</name></author>"),
            ["<img src=x onerror=alert(1)>"]
        );
    }

    #[test]
    fn an_article_the_feed_does_not_hold_has_no_author_lookup() {
        let saved = parse_atom(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>f</id><title>F</title>
            <updated>2026-01-01T00:00:00Z</updated></feed>"#,
        )
        .unwrap();
        assert_eq!(entry_author_names(&saved, "missing"), None);
    }

    #[test]
    fn parsed_rss_authors_survive_saving_as_usable_names() {
        let item = |link: &str, who: &str| {
            format!(
                "<item><title>{link}</title><link>https://example.test/{link}</link>{who}</item>"
            )
        };
        let xml = format!(
            r#"<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel>
            <title>F</title><link>https://example.test/</link><description>d</description>{}{}{}{}</channel></rss>"#,
            item("named", "<author>jane@example.org (Jane Doe)</author>"),
            item("bare", "<author>jane@example.org</author>"),
            item("creator", "<dc:creator>Roe</dc:creator>"),
            item("none", ""),
        );
        let saved = parse_atom(&String::from_utf8(atom_to_xml(&refreshed(&xml)).unwrap()).unwrap())
            .unwrap();
        let authors = |link: &str| {
            entry_author_names(
                &saved,
                &entry_article_id(&format!("https://example.test/{link}")),
            )
            .unwrap()
        };
        assert_eq!(authors("named"), ["Jane Doe"]);
        assert!(authors("bare").is_empty());
        assert_eq!(authors("creator"), ["Roe"]);
        assert!(authors("none").is_empty());
    }
}
