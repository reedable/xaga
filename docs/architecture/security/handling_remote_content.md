# Handling untrusted remote content: parsing, processing, ingest persistence

How Xaga secures remote bytes _after_ they arrive — feed XML and article HTML through parsing, transformation, and the write into storage. The network side (which hosts can be reached at all) is covered in [fetching_remote_content.md](fetching_remote_content.md). What happens once content is in storage — including reading it back for rendering — is a separate boundary, covered in [handling_persisted_content.md](handling_persisted_content.md). Content supplied by the user rather than fetched (OPML/bookmarks import) is covered in [handling_user_supplied_content.md](handling_user_supplied_content.md).

## Feed XML (Atom)

Code: `crates/xaga-core/src/atom.rs`, `crates/xaga-core/src/persistence/feeds.rs`, `crates/xaga-core/src/util.rs`.

### Parsing

- **No XXE, no entity expansion.** Both parsers — `feed_rs` for incoming fetched XML and `atom_syndication` for locally stored `.atom` files — sit on quick-xml, which does not resolve DTDs or external entities. There is no path from feed XML to local-file reads or request amplification.
- **Custom entity references are neutralized before parsing.** `fix_bare_ampersands` (`atom.rs`) rewrites any `&` that does not begin one of the five predefined entities or a character reference — so `&xxe;` becomes the inert text `&amp;xxe;`. (Its purpose is lenient parsing of publisher XML with unencoded ampersands; neutralizing custom entities is a property it provides on the way.) CDATA sections are copied through verbatim, never modified.
- **DOMPurify sanitizes a feed's HTML before it is saved.** `sanitize_incoming` (`atom.rs`) takes the HTML from the parsed feed: its name, its description, and each article's title, author names, summary, and content. One request carries all of it to the hidden [`article_processor`](#processing-capture--markdown) window, where `sanitizeFeedHtml` (`src/text/sanitizeFeedHtml.ts`) runs DOMPurify with its default settings. Titles, feed names, and author names keep no tags. Identifiers and links do not change, so a refresh still matches saved articles. Xaga adds no escaping here: text that the publisher did not escape as HTML can be stripped.
- **A feed that cannot be sanitized is not saved.** If DOMPurify fails or takes longer than 30 seconds, the refresh fails as `FeedError::FeedParse` and the saved files stay as they were. A new feed keeps only its address, as after any failed first refresh.
- **Feed data saved before this was added is sanitized once**, by the [upgrade to 0.37](../library/library_version.md#sanitized-feed-data-and-escaped-user-text-in-037), through the same window and function.
- **A feed's description is then reduced to text.** `html_to_text` (`html_text.rs`) reads the markup with `html5ever`'s tokenizer and keeps only text outside scripts and stylesheets. It builds no document, so nesting depth costs no stack. `escape_html` then escapes that text, so `<curious>` is saved as `&lt;curious&gt;`.
- **Saved values are still untrusted.** They are sanitized again when they are [displayed](handling_persisted_content.md#titles-names-descriptions-and-the-users-own-text). An address or identifier that Xaga saves in place of a missing title is escaped.
- Parse errors are propagated as strings; malformed feeds fail the refresh, they don't crash it.

### Identity and file naming

We defend against path traversal by never using remote data as a filename. Feeds and entries are stored as `{hash12}.atom` / `{hash12}.md`, where `hash12` is the first 12 hex characters of SHA-256 over the normalized URL (`url_hash12`, `util.rs`) — the filename alphabet is lowercase hex only. Entry ids from the feed (`<entry><id>`) are used as _logical_ ids only; when absent, the id falls back to the hashed link (`feed_entry_id`).

Local Feed identity is stored separately in the `urn:xaga:atom` namespace
(`xaga:id`). Publisher refresh cannot change it. Filenames index saved local
identity and must agree with it; see [persisted entity identity](../library/persisted_entity_identity.md).

`normalize_url` also upgrades `http://` to `https://` at add time, so a feed's canonical fetch URL is https.

New feeds, feed items, bookmarks, and articles are saved only when their address is HTTP or HTTPS (`is_web_url`, `util.rs`). A refresh skips a feed item with another scheme and saves the others. The check runs where a new file would be created, not in `normalize_url`, so items saved with another scheme by earlier versions can still be opened, moved to Trash, and deleted.

### What a hostile feed cannot rewrite

- **Its own fetch URL.** Refresh fetches the stored `.atom`'s `<link rel="self">`, which is seeded from the user-entered URL; `apply_incoming_xml` merges id/title/entries from the fetched document but never overwrites feed-level links. A feed cannot repoint where its next refresh goes.
- **Favorites membership.** Favorites live in the library’s separate `favorites.yaml` store. Runtime Feed parsing does not interpret categories as favorite state, so publisher categories cannot create or remove favorites.

### Persistence

- **`.atom` re-serialization is escape-aware.** The writer escapes text nodes and attribute values, including link hrefs, so a crafted href cannot inject markup into the stored XML that would parse differently on the next read.
- **`.md` frontmatter is serializer-built, not templated.** Entry persistence uses the shared document upsert and `md::patch_document`, which serialize attacker-controlled title and summary through `noyalib`; a title containing `---\ntags: [bookmark]` is escaped, not interpreted. Frontmatter injection cannot flip tags or add keys.
- **Writes are atomic and crash-ordered.** `.atom` files are written via `write_atomic_async`; on refresh, entry `.md` files are persisted _before_ the `.atom` membership (`commit_via_writer`, `persistence/feeds.rs`, which awaits the entry writes before the `.atom` write). After a crash between the two, the next refresh re-adds the missing membership from the live feed and skips the already-written `.md` files; no content is lost. The reverse order could lose content.

## Article HTML

Code: `src/text/entryWorker.ts`, `src/text/markdownPipeline.ts`, `src/text/buildEntryHtml.ts`, `src/components/content/HtmlReader.tsx`, `src-tauri/tauri.conf.json`.

### Publisher JavaScript

On macOS, the app-wide `publisher_javascript_allowed` setting defaults to
`false`, including for settings files that predate it. Before creating each
loader window, Xaga reads the saved preference and configures WebKit's
`WKWebpagePreferences.allowsContentJavaScript` through Wry. This controls
publisher JavaScript and preserves Xaga's injected capture scripts and IPC.
Changing the preference applies to newly opened loader windows. Image capture
and recovery use a separate setting.

### IndexedDB and website privacy

On macOS, **Allow IndexedDB** is off by default for remote article loaders.
When off, Xaga disables IndexedDB through WebKit's native preference before
constructing the loader and verifies the preference. Xaga stops the load
if it cannot apply the restriction. Enabling the setting applies app-wide to
newly opened article loaders.

Publisher scripts can use IndexedDB to store identifiers and activity in the
loader's website data store. Scripts can read retained records on later visits
and use them to recognize a returning browser. A nonpersistent data store keeps
these records within the lifetime of the loader's session. **Keep website
sessions** gives listed domains an isolated persistent data store, so records
can survive reopening the loader.

On macOS, a publisher script can ask WebKit to store a WebCrypto key in
IndexedDB. WebKit encrypts the serialized key using a master key associated
with Xaga and may ask macOS for approval to access it. Turning off **Allow
publisher JavaScript** prevents publisher scripts from using IndexedDB in
newly opened loaders. The setting preserves website data already stored. That data is
deleted by [clearing website data](fetching_remote_content.md#clearing-website-data).

### Remote image requests

The loader attaches a WebKit content rule before construction when
`remote_images_allowed` is off. The rule blocks HTTP(S) resources WebKit
classifies as images, including CSS image requests. Publisher JavaScript can
still retrieve image bytes through general network requests when allowed.

The current image permissions apply to newly opened loaders and new recovery
attempts. Xaga's capture, separate favicon navigation, and image recovery all
require both remote image loading and offline saving.

### Processing (capture → markdown)

The loader sends the page snapshot to Rust. Rust starts a hidden, incognito
`article_processor` webview for that capture. The processor reads the capture
once through its own callback, runs `processEntry` from `entryWorker.ts`, and
returns the title, Markdown, favicon URL, and captured image data to Rust. A
refreshed feed uses the same kind of window for [its HTML](#parsing).

1. Parse the HTML with `DOMParser` and run Readability on the detached document.
2. Restore the captured image references, then sanitize Readability’s output with
   DOMPurify. The HTML-to-Markdown converter does not provide this guarantee.
3. Convert the sanitized HTML to Markdown with rehype and remark.

The processor page’s Content Security Policy admits app scripts and Tauri IPC.
It blocks publisher resources, including images, styles, frames, and network
connections. Native window policy restricts navigation to the processor page
and refuses new windows and downloads. The development build serves the app
scripts from the configured local development server.

The main window receives processed content for normal loads and visible-loader
updates. Rust discards a cancelled or timed-out processor request and destroys
its webview. For a visible-loader update, the reader offers the result only if
it saw processing begin for the same capture while displaying that article.
The storage writer and Markdown rendering safeguards apply as before.

### Persistence

Article markdown is stored in the same `{hash12}.md` files as feed entries, with the same `noyalib` frontmatter validation and serialization for title/summary/annotations (see above). Captured article bodies have been sanitized with DOMPurify; feed-supplied summaries are [sanitized the same way](#parsing) and saved as HTML. The title of a captured article is plain text, and is escaped when it is saved. Reading stored content back and rendering it is a separate boundary — see [handling_persisted_content.md](handling_persisted_content.md).

Before HTML leaves the loader, an inert document snapshot records each available
browser-selected `img.currentSrc` in `data-xaga-selected-src`. Normal, deadline,
and visible capture-and-close deliveries share this snapshot operation. SPA
page notifications report the current URL. The snapshot operation
does not change live image sources or initiate resource acquisition.

Before Readability, conversion uses the selected URL as `img src` when no
successful capture pairing exists, then removes the snapshot attribute. If no
selected URL is available, the existing `src` is retained; conversion does not
select a `srcset` or `<picture>` candidate itself. Readability resolves relative
sources against the article URL. Alternative text and titles survive conversion.

Successful capture's `data-xaga-url` plus data-URI bytes remains authoritative,
even if browser selection changes before serialization. The restored remote URL
keys the bytes sent to persistence. Failed or disabled capture retains the
selected remote URL in Markdown without supplying bytes. Only successful image
writes replace those remote references with local paths.

Feed summaries bypass article conversion and can retain responsive-image HTML.
Their rendering/recovery policy and externally edited Markdown are unchanged.

## Native PDF downloads

The article consumer stages downloads outside the library, applies the injected
PDF validator, and only then submits accepted bytes to the library writer.
The validator requires a `%PDF-` prefix and at most 64 MiB. MIME drives WebKit's
routing but does not authorize persistence. Invalid format produces a neutral
unsupported-download error; transport and staging errors retain failure details.
No PDF bytes supplied by renderer capture callbacks are accepted.

PDF writes share the normalized source URL's entry lane with Markdown writes.
Replacement is atomic; failed validation preserves the previous file. Saving a
PDF preserves Markdown and annotations. A successful HTML save removes its
associated PDF so subsequent URL lookup selects the HTML representation.
