# Handling user-supplied content: typed text, OPML and bookmarks.html import

How Xaga secures content the user supplies directly rather than fetches: text typed in Xaga, and an imported OPML feed list or `bookmarks.html` file. Both files arrive as a local file the user selects via a Rust-owned file dialog, never as a path or content taken from the webview — see [command_surface.md](command_surface.md) for why file selection stays in Rust; this document covers what happens to the file's _content_ once selected, not who is allowed to trigger the read.

A manually entered feed URL becomes Remote content once fetched (see [handling_remote_content.md](handling_remote_content.md)); a Feed name that the user types is plain text, and is escaped when it is saved, so `News <local>` is saved as `News &lt;local&gt;`. [handling_persisted_content.md](handling_persisted_content.md) covers how saved content is displayed, whatever its source.

Code: `src-tauri/src/native/feeds.rs`, `src-tauri/src/native/bookmarks.rs`, `crates/xaga-core/src/persistence/opml.rs`, `crates/xaga-core/src/persistence/bookmarks.rs`.

## Text that the user types

For a Feed, the publisher escapes and Xaga sanitizes. For text that the user types, Xaga is
both the publisher and the reader, so it does both. This covers Topic titles and summaries,
the highlighted text and comment of an annotation, article comments, and the names of Tags,
Smart Folders and folders in Favorites.

| Step                     | Value                  |
| ------------------------ | ---------------------- |
| The user types           | `Using <canvas>`       |
| Capture escapes          | `Using &lt;canvas&gt;` |
| Capture sanitizes, saves | `Using &lt;canvas&gt;` |
| Display sanitizes, shows | `Using <canvas>`       |

- **Capture** is `sanitizeUserText` (`src/text/sanitizeText.ts`), called in
  `src/platform/TauriPlatform.ts` for every command that saves one of these values. It escapes
  first, because sanitizing text that is not escaped would remove words such as `<canvas>`.
  Rust saves what it receives and does not escape it again.
- **Display** is `sanitizeText`, once, in `src/platform/native/payloads.ts`. See
  [handling_persisted_content.md](handling_persisted_content.md#titles-names-descriptions-and-the-users-own-text).

## Resource bound

`native::feeds::import_feeds` and `native::bookmarks::import_bookmarks` check the file's size via `tokio::fs::metadata` against the `import_max_bytes` setting (default 64 MiB, `DEFAULT_IMPORT_MAX_BYTES`, `src-tauri/src/settings.rs`) and refuse the import before ever reading the file if it's exceeded — the oversized file is never loaded into memory. This is a single cap shared by both formats rather than one per format: a format-specific split would tighten the ceiling for the smaller of the two (OPML), but adds a second number the user must reason about, for a cap whose purpose is protecting the user from an oversized file by accident, not from an adversary shaping one format differently from the other. Settings → General → Maximum import file size edits this cap in MiB. Saving persists the byte count under the account lock and updates the running process; the next feed or bookmark import uses it. The control accepts positive whole MiB and saves valid changes on blur, Enter, or a Settings-window close request. Closing waits for persistence; invalid edits or a refused write keep the window open. The setter requires whole MiB expressed in bytes, within JavaScript’s maximum safe integer.

## OPML (feed list)

`parse_opml` (`persistence/opml.rs`) reads the file with `quick_xml` directly — the same parser family as the Feed XML pipeline, so it inherits the same property: no DTD resolution, no external entity expansion, no path from an imported OPML file to a local-file read or request amplification. Only `xmlUrl` attribute values are extracted; nothing else in the document is interpreted or persisted. Each extracted URL is XML-unescaped, trimmed, and then handed to the same `normalize_url` + `add_feed` path (through `add_feed_and_index`, `commands/feed_ingest.rs`) a manually-entered feed URL would use. `add_feed` rejects a new feed whose address is not HTTP or HTTPS, and the import counts it as failed. From that point on, each URL becomes Remote content and falls under `handling_remote_content.md`. No separate parsed-URL count cap is applied. Native file selection prevents a compromised renderer from choosing an import file to trigger many fetches, and the file byte cap also bounds how many URLs it can contain.

## bookmarks.html (Netscape bookmark file)

`bookmarks::parse` (`persistence/bookmarks.rs`) parses the file with `scraper` (html5ever) — a different parser from both the OPML/Atom (quick-xml) and Article HTML (Readability+DOMPurify) pipelines. It selects `dl dt a` elements and reads:

- **`href`** — passed through `normalize_url`, same validation a manually entered feed/article URL gets. Entries whose URL fails to normalize, or is not HTTP or HTTPS, are skipped, not imported.
- **Link text (title) and the following `<dd>` (the bookmark format’s description, saved as the summary)** — read via `.text()`, which yields only text nodes. There is no DOMPurify-equivalent sanitization step here, and none is needed for the same reason the Rendering path doesn't rely on it either: `.text()` discards markup by construction, so no HTML from the bookmarks file can survive into the extracted title/description as anything but inert text. Both are escaped when they are saved, because saved titles and summaries are read as HTML.
- **`color`** — accepted only when it matches a shared swatch palette identifier. A missing or unsupported color leaves an existing article's color as it is, and a new article without one.
- **`tags`** — split on commas, trimmed, and stripped of empty names. Each name is escaped, then matched to a Tag or creates one through the same registry operation as a name the user types, so it is subject to the same comparison rules and the registry's size limit. A file can create as many Tags as it names within the import size limit.
- **`add_date`/`published_at`/`last_modified`** — parsed as integers via `str::parse::<i64>`; unparseable values are silently dropped (`None`), never propagated as an error.

Extracted entries are persisted through `write_read_entry` / `add_bookmark` (`persistence/entries.rs`) in the serialized Entry writer lane, the same strict `noyalib` frontmatter field-patching used for Feed XML and Article HTML entries — see `handling_remote_content.md`, "Persistence." Title and summary injection into frontmatter is bounded the same way regardless of whether the entry originated from a fetched feed or an imported bookmark.

Each entry also records when it was imported. Xaga supplies that date; the file cannot.

### What an exported file holds

**Export Saved Articles…** writes every article and stored PDF that the [Saved rule](../library/organization_model.md#saved) accepts, and exporting a Tag writes the articles that have it. Both leave out Trash. The file holds the fields above, including **all** the tags of each article, so it can reveal more than the user meant to share; the User Guide says to check them first. It never holds comments, annotations or their tags, article text, images, or PDF files. Titles, descriptions and Tag names are written as the user sees them, and text is HTML-escaped once when it is written.

## What a hostile import file cannot do

- **Choose its own path or bypass the dialog.** Both `import_feeds` and `import_bookmarks` are `pub(crate)` functions, not `#[tauri::command]`s — the file dialog runs in Rust and the chosen path never round-trips through the webview (`native/feeds.rs`, `native/bookmarks.rs`). A compromised renderer has no invoke door to redirect an import at an arbitrary file.
- **Aim a fetch at an attacker-controlled address via a huge URL list**, per the OPML section above — the network proxy (`fetching_remote_content.md`) still validates every URL's resolved address regardless of how many the import produces.

## Import outcomes

Native import/export events carry structured errors with a user-safe `message` and an empty `detail`; technical errors are logged before emission. Import results carry a numeric `failed` count rather than failed-entry strings. The frontend reports complete and partial failures through the shared error display and retains successful imports.

Files above the shared byte cap return `import:too-large`, directing users to increase Maximum import file size in Settings → General or use a smaller file.
