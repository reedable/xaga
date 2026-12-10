# Handling persisted content: reading storage back as untrusted input

Treat content read from storage as untrusted, even if it was sanitized before saving. Display-time checks do not rely on the ingest checks described in [handling remote content](handling_remote_content.md) and [handling user-supplied content](handling_user_supplied_content.md). The same rendering controls apply to remote articles, imports, and content received through IPC, including user-authored annotations.

Code: `src/text/markdownPipeline.ts`, `src/text/buildEntryHtml.ts`, `src/components/content/HtmlReader.tsx`, `src-tauri/tauri.conf.json`.

## Discovery and recovery diagnostics

Library discovery and recovery warn once per skipped Markdown or Atom parse
failure within a traversal. Each warning identifies the operation and file path
and includes a parser category and location when available. YAML locations are
relative to frontmatter, and XML byte offsets refer to the input after bare
ampersand repair. Warnings omit parser excerpts and saved document contents.
Later traversals can warn again if the problem persists.

Valid records continue to be processed. A parse failure makes discovery
incomplete, so recovery withholds absence-based deletions from the derived
index. The warnings are diagnostic log entries. Identity conflicts follow the
[persisted entity identity](../library/persisted_entity_identity.md) contract.

## Rendering (markdown → reading pane)

The rendering path applies its own controls and does not depend on ingest-time sanitization having happened or having been sufficient.

- **Rendered output is sanitized with DOMPurify at render.** `markdownToHtml` (`markdownPipeline.ts`) parses embedded HTML (`remark-rehype` with `allowDangerousHtml` + `rehype-raw`) so HTML-bearing fields (e.g. feed summaries, which are stored as feed-supplied HTML) render, and passes the serialized output through `DOMPurify.sanitize` before it reaches `buildEntryHtml`. DOMPurify is the explicit, render-side sanitization control; it does not rely on ingest-time sanitization.
- **The pipeline is inert up to the sanitizer.** Every stage before DOMPurify (remark/rehype, including `rehype-raw`'s parse5) transforms strings and plain JS syntax trees — no DOM node construction, no `Image`, no capability to execute content or emit a network request at any stage (the configured pipeline runs in plain Node, where any DOM API access throws). DOMPurify's own parse uses a document with no browsing context, which loads no subresources and executes no scripts. Sanitization is placed **last**, closest to the sink: sanitizing before the markdown transforms would re-parse sanitized output through different parsers (the mXSS pattern). Same assumption and fallback as ingest (`entryWorker.ts`): if any pre-sanitizer stage is ever replaced with one that renders or executes content, sanitization must move before it.
- **The reading pane is a sandboxed, opaque-origin iframe.** `sandbox="allow-scripts"` only (`HtmlReader.tsx:340`) — no `allow-same-origin` — so the reading pane document has an opaque origin: no access to the app's DOM, IPC, or storage. Content is delivered as a `Blob` URL via `location.replace` and the object URL is revoked after load.
- **The reading pane's own script is CSP-hash-pinned.** The bundled CSP (`tauri.conf.json`) has `script-src 'self' 'sha256-…'` with no `unsafe-inline`; the single inline reading pane script is byte-stable and its hash is allow-listed. `node scripts/csp-hash.mjs --check` verifies the configured hash and runs before every production frontend build; run the command without `--check` to print a replacement value. No other inline script can execute in the app's pages.
- **Annotations enter the reading pane through a JSON data island**, a non-executed `<script type="application/json">` block (`buildEntryHtml.ts:89-102`). Every `<` in the JSON is escaped to `\u003c`, so annotation text containing `</script>` or `<!--` cannot break out of the island element.
- **The canonical saved title is reading pane text, not article content.** The builder
  escapes it as text and emits `<header><h1>` as a sibling immediately before
  `<article>`. It is never interpolated as trusted HTML. A publisher-supplied
  heading already present in the saved body is left unchanged, so duplicate
  headings are possible by design.
- **Compact-title presentation belongs to Xaga's reading pane builder.** It is tied to
  the iframe's scroll container and is not a general lliwio-css typography
  primitive. Without a reduced-motion preference, the header stays sticky and
  its heading compacts over the initial scroll range; the opaque theme
  background keeps article text from showing through, and a scroll-linked rule
  shows reading progress. With reduced motion, the title remains in normal
  document flow and the hidden layout spacer is not rendered. The visible title
  text is capped at `20vh`, rounded to a complete line; exceptionally malformed
  titles may therefore end with a hard visual cutoff, while their complete text
  remains in the document for assistive technology. The duplicate layout spacer
  is `aria-hidden` and excluded from the reading pane's Find traversal.
- **Estimated reading time is computed inside the reader document.** When
  rendering the article body, the builder enables the estimate. The iframe
  script segments the body's rendered text with `Intl.Segmenter` in word mode
  and rounds up at 200 word-like segments per minute. It inserts the estimate
  outside `<article>` and excludes it from Find. Feed summaries and bodies
  without word-like text omit the estimate.
- **Annotation identity is scoped to `<article>`.** Stored-highlight traversal,
  occurrence counting, and new-selection lookup exclude the sibling header.
  Selections wholly inside the header or crossing the header/article boundary
  are refused, so adding or changing the displayed title cannot shift an
  existing annotation occurrence or create an annotation over reading pane metadata.
- **`postMessage` traffic is source-checked.** The parent only accepts messages whose `source` is the reading pane iframe's own `contentWindow` (`HtmlReader.tsx:273-276`), so a sibling frame (e.g. the PDF viewer) or any window holding a reference cannot spoof reading pane events such as link opens.
- **No raw-HTML sinks in the app UI.** The React tree contains no `dangerouslySetInnerHTML` and no `srcdoc`; feed titles/summaries render as React text nodes, which are escaped by construction.
- The app shell CSP also sets `object-src 'none'`, `base-uri 'self'`, `form-action 'none'`, and restricts `connect-src` to the IPC endpoints.
- The bundled main and Settings windows allow frames from the app origin and Blob URLs through `frame-src 'self' blob:`. The article reader and inline PDF viewer use Blob URLs. Live publisher pages open in the article loader.

## Images in summaries and bodies

Feed ingestion continues to store the supplied summary in entry frontmatter,
including remote image references. It does not acquire or localize those images.
Summary images, uncaptured body images, and manually inserted remote references
use the same recovery and presentation path when their content is viewed.

`prepareEntryImages` resolves local image references in HTML, inline CSS and embedded stylesheets to
local data URIs. Remote HTML `img` sources and responsive candidates are removed
before reaching the reading pane. CSS declarations with unavailable URL or
image-set resources and external stylesheet imports are removed. The bundled `img-src` permits only self and data
images. This policy does not assume that every UI request passes through the proxy.
An unavailable image displays its nonempty alternative text, then its title when
that adds content; without either, it displays “Image unavailable.” Decode failures
use the same presentation. Stored content is not changed to this fallback text.

Inline SVG is different from an SVG resource displayed through `img` or a CSS
image property. DOMPurify removes inline SVG scripts and event handlers, but
SVG resource references such as `image href`, `xlink:href`, and `feImage href`
can survive sanitization and image preparation. Their network loading is
restricted by the reading pane's CSP. Sanitization alone does not block every network request:
the native no-CSP control requests external SVG images even after the production
sanitizer and preparation functions have run.

The native SVG probe described in
[fetching_remote_content.md](fetching_remote_content.md) verifies that the tested
references make no network requests under the exact app CSP. It also verifies
that SVG data resources used as HTML/CSS images load without executing scripts
or fetching their nested resources in the tested WebKit image contexts. This
does not imply that stored SVG bytes have been sanitized or that opening those
bytes as a top-level document has the same protections.

Favicons are shared, extensionless resources keyed by normalized source URL under
`metadata/favicons/`. The toolbar renders them as local image data, never as inline markup
or a remote URL. Opening a cached article performs no favicon request. A remote
load of a new or refreshed article reacquires its current icon when both image
permissions are enabled. Successful
validation atomically replaces the shared resource, while failure preserves the
cached bytes. Read-only instances can display but not replace shared resources.

Favicon acquisition remains independent per article load; there is no shared
in-flight request registry. Xaga's article loading is user-driven, cached reads
do not reacquire icons, and navigation cancels the previous load. Brief overlap
is possible, but no recurring duplicate-fetch cost has been established for
that workflow. Shared favicon writes are atomic. Add request coalescing only if
observed duplicate acquisition warrants its cancellation and lifecycle complexity.

The existing account setting `load_remote_image` stores **Save article images for
offline viewing**. The separate `remote_images_allowed` setting stores **Load
remote images**. Both default to off when absent. An existing offline-saving
value retains its meaning. Recovery and saving new remote image bytes require
both settings. Saved local images remain visible, and refreshed Markdown reuses
previously saved image files for matching URLs.

Capture diagnostics distinguish the preference from actual fetch attempts and
explain skipped capture, including when the page exhausts the loader deadline
before fetching begins. See [Article loading diagnostics](../runtime/article_loading_diagnostics.md#article-image-capture).

The reading pane displays local content before waiting for recovery. Only the currently
viewed field is recovered. Acquisition uses an isolated image-purpose loader;
neither the main webview nor the reading pane fetches the remote resource. Reference
spans are discovered with Markdown, HTML and CSS parsers, preserving the source
text outside the replaced destinations. The original remote URL determines image
storage identity, including when acquisition redirects.

Article ingestion preserves the browser-selected responsive image URL as an
ordinary Markdown image destination, even if capture was disabled or failed.
That retained URL is eligible for the existing setting-gated recovery path; it
does not permit remote loading in the reading pane.

Recovery discovers inline Markdown image destinations, HTML `img src`, and CSS
image references. It does not resolve reference-style Markdown image definitions
or candidates supplied only through `srcset` or `<picture><source>`. Rendering
removes responsive candidates and uses an available `img src`; without a usable
source, the image receives the common unavailable presentation.

### Manual edits and article refresh

Refreshing an article from its website replaces the saved Markdown body with
newly captured content. Any manual edits to that body are lost, including added
text, changed links, and reference-style images. Refresh does not merge those
edits with the remote page. Keep a separate copy if you need to preserve them.
This replacement concerns article content: annotations, tags, reading state,
and other omitted frontmatter fields retain the preservation rules below.

### Reference-style images in edited Markdown

Xaga's article capture writes inline images (`![alt](URL)`), not reference-style
images such as `![alt][photo]` with a separate `[photo]: URL` definition. Reference
style therefore suggests manual editing or externally authored Markdown; it is
not evidence of a capture failure or an unintended edit.

Markdown rendering resolves these definitions, but image recovery does not
download or rewrite their remote destinations, even when image recovery is
enabled. The reading pane applies the same local-only image policy: a supported
local image can display; a remote image receives the alternative-text/title or
“Image unavailable” presentation described above. This fallback changes only
the display, leaving the saved reference and definition untouched. No additional
automatic conversion or recovery is required for this form.

### Recovery writes

`recover_entry_images` captures the library/writer at invocation. After loading,
`LibraryWriter::recover_images` rereads the entry inside its writer lane and
compares the targeted field with the snapshot that initiated recovery. A changed
field is returned without replacement. A successful write saves image files
before replacing their references with local paths. Failed acquisition or image
writes leave those references untouched. Summary-only recovery preserves the
body, and body-only recovery preserves the summary. Unrelated metadata,
annotations, read state and the stored PDF representation are preserved. Recovery
never creates a missing entry. Cleanup considers references throughout the saved
document. Reading in a read-only library does not initiate recovery downloads.

Validation covers exact source preservation, stale-field refusal, failed writes,
HTML/CSS local resolution, unavailable-image presentation and the preference check.
Network and sandbox behavior require native/bundled checks; Node tests alone do
not establish those properties.

The [resource verification guide](../../development/resource_verification.md)
describes the writer, command, presentation and native-download checks, together
with the separate bundled macOS Downloads authorization procedure. Missing
hash-only local references cannot initiate automatic repair: the source URL is
not retained. Explicit article refresh can reacquire resources found on the page.

## Responsive images in feed summaries: recovery options

This is an investigation of a current limitation, not an approved recovery policy.
Feed ingestion preserves supplied summary HTML. The article loader's selected-URL
snapshot does not apply: a summary is stored markup, with no live publisher page
or browser-selected `currentSrc` at ingestion.

The synthetic fixtures in `src/text/summaryResponsiveImages.test.ts` reproduce
these results using the production discovery, conversion, and preparation functions:

| Summary markup                                             | Recovery discovers                            | Reading pane before recovery                         |
| ---------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------------- |
| `img srcset` with density alternatives, no `src`           | Nothing                                       | Alternative text/unavailable presentation            |
| `img srcset` with width alternatives and `sizes`, no `src` | Nothing                                       | Alternative text/unavailable presentation            |
| `picture` with media alternatives and no fallback `src`    | Nothing                                       | Alternative text/unavailable presentation            |
| `picture` with format alternatives and fallback `src`      | Only the fallback                             | Alternative text until fallback recovery succeeds    |
| Relative fallback `src` with density alternatives          | Absolute URL resolved against the article URL | Alternative text until fallback recovery succeeds    |
| Already-local fallback plus remote responsive alternatives | No remote candidate                           | Local fallback, with responsive alternatives removed |

Unsupported type alternatives do not prevent discovery of an ordinary fallback.
This does not establish that any proposed candidate can be decoded: acquisition
validation and rendering failure handling remain necessary. These fixtures
establish behavior, not how prevalent these patterns are in real subscriptions.

The [HTML image selection model](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source)
depends on more than URL order: density, source size, media conditions, supported
formats, and the user agent's selection behavior matter. A first/largest-URL
heuristic would be a new product policy, not equivalent browser selection.

Three bounded choices are available:

| Choice                                        | User-visible behavior                                                             | Cost and limits                                                                                                                                     |
| --------------------------------------------- | --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep fallback-only recovery                   | Summaries without `img src` continue to show alternative text                     | No new selection or acquisition; responsive-only gap remains                                                                                        |
| Recover one selected image per image position | A successful recovery replaces the unavailable presentation with one cached image | Needs an explicit selection environment and fallback policy; saved choice does not adapt after viewport/DPR changes                                 |
| Preserve and localize responsive alternatives | Local candidates can vary with viewport/media/type support                        | Multiple acquisitions, budgets and deduplication; parser-aware rewriting and renderer changes; largest privacy and compatibility verification scope |

For a single-image policy, density candidates need a target density; width
candidates also need a defined source size. Media alternatives need a defined
viewport/environment, and type alternatives need capability checks and a rule
for failed decoding. Relative candidates must resolve against the same article
URL used by current recovery. An isolated browser could choose more faithfully
than a custom selector, but loading responsive markup can initiate requests
before selection is observed. Its network behavior and layout environment would
need native verification; the existing image-purpose loader currently acquires
one URL, rather than selecting from a summary fragment.

For persistence, inserting a chosen local `img src` while retaining responsive
markup preserves source information, but the current renderer still strips those
alternatives and displays the cached fallback. Flattening a whole `picture` to
one `img` makes snapshot behavior explicit but loses the original alternatives.
Localizing every candidate preserves responsive behavior only if preparation is
extended to retain validated local candidates; remote candidates must still be
removed before rendering. Today's URL-span `ImagePatch` cannot insert a missing
`src` or replace a whole responsive structure without an extended, validated
patch contract.

Any implementation must require both **Load remote images** and **Save article
images for offline viewing** for remote acquisition, display available local
content first, and use isolated native
acquisition with existing validation and budgets. Failed acquisitions must leave
stored source unchanged. A stale summary must refuse rewriting under the writer
lane; unrelated summary text, article body, annotations and tags stay intact.
Navigating away must not let a late result update the newly opened article.
Reopening a successfully recovered summary should use the local resource without
repeating acquisition. Feed ingestion and externally edited article bodies are
outside this decision.

No production behavior is changed by this investigation. A selection/rewrite
policy must be approved before implementation is scoped.

## Preserving frontmatter during writes

Markdown file framing is intentionally assembled by the application: an opening
`---` delimiter, frontmatter serialized by noyalib, a closing `---` delimiter,
and the Markdown body. This framing is accepted; YAML field syntax, quoting,
indentation, and collections are delegated to the serializer. The framing code
is `crates/xaga-core/src/md.rs::patch_document`.

Existing entry and topic documents are validated before modification, including
saved identity against the filename lookup index. See [persisted entity identity](../library/persisted_entity_identity.md). Malformed
frontmatter aborts the operation; a parse failure must not trigger replacement
with fresh defaults. Article saves validate before storing images as well.

Writes parse frontmatter into a mapping, apply supplied field values, and use
noyalib to serialize the complete mapping. YAML formatting and comments are not
retained by serialization. Block scalars are disabled in noyalib serialization
so embedded carriage returns are escaped in quoted strings and survive a
round trip; noyalib 0.0.15 block scalar output fails on these summaries. Article body saves preserve the values of tags, aliases,
annotations, and other omitted fields. The unsupported `images` frontmatter field is
removed on ordinary saves, as required by `crash_consistency.md`. Omitted summary, publication dates, and favicon
values preserve their existing values. Annotation changes edit the annotations
field; whole-article comment changes patch only top-level `note` and clearing removes
that field. Tag changes edit tags. Pin changes atomically replace the separate
`pins.yaml` store without changing entity content. Reading-state changes patch `is_unread`
and leave tags untouched; the serializer omits `is_unread: false`. Metadata-only operations preserve the
exact Markdown body. Topic edits preserve unrelated frontmatter and body.
The `persistence::documents` module owns Markdown write validation. Ordinary
field updates use `upsert`; identity-only repair and lossless Annotation tag
patches use that same controlled write boundary.
It reads the existing file, or starts with empty frontmatter if the file is absent,
and applies the supplied fields through the same patch operation. Omitted fields
remain untouched; supplied values (including empty values) are stored as supplied.
Read and validation failures abort the operation.
The generic atomic writer rejects `.md` paths. Its Markdown counterpart accepts
only a validated document constructed inside the document persistence module.

Edits remain inside the existing library-writer lanes and use atomic file
replacement. The same strict parser policy validates both input and output.
Article image cleanup considers references throughout the saved document,
including frontmatter, so a body refresh does not delete summary-only images.

## Repairing summaries from local Atom

Run `xaga-cli --data-dir /path/to/library articles repair-summaries` to restore
article summaries lost from frontmatter. The command reads the library's local
`feeds/*.atom` and `entries/*.md`; it does not fetch remote content.

Only an absent `summary` key is eligible. Existing values, including an empty
string or null, are left untouched. Entries are matched by normalized source URL.
A nonempty local Atom summary is applied through the shared Markdown upsert under
the library lock and entry writer lane, preserving the body and other fields
(subject to the unsupported `images` removal rule above). The command does
not create missing articles. If no local summary is available, it leaves the
article unchanged.

Use `xaga-cli --dry-run --data-dir /path/to/library articles repair-summaries`
to run the same scan and report would-repair, skipped, unavailable, and error
counts without submitting any article writes. Before counting a repair, dry-run
uses the same frontmatter patch serializer and output parser as the write path;
serialization failures are reported as errors. The flag also works after the
subcommand. Dry-run uses the same library lock as repair.

The command prints repaired, skipped, unavailable, and error counts. Malformed
files are reported and left untouched; other articles continue. Errors produce
a nonzero exit status. Close the app before running if it holds the library lock.
Regression coverage lives in `persistence/summary_repair.rs`.

## Testing caveat

The CSP is enforced only in the bundled Tauri app, not under the Vite dev server. Any verification of CSP/iframe/sandbox behavior must use `tauri build`, not `tauri dev`.

Verified against the running `tauri dev` server (Vite at `http://localhost:1420`): the served document has no CSP `<meta>` tag (`document.querySelector('meta[http-equiv="Content-Security-Policy"]')` returns `undefined`) and no `Content-Security-Policy` response header. Tauri's v2 config reference states the `csp` value is also injected on dev when `devCsp` is unset; Xaga's dev setup does not appear to match that.

## Stored PDFs

PDF lookup derives `pdfs/{hash12}.pdf` from a normalized HTTP(S) source URL inside
the active library. Reads reject nonregular files and symlink directories, bound
the bytes to 64 MiB, and recheck the `%PDF-` signature. A missing file proceeds to
normal article lookup/ingestion; an invalid stored file reports an error. Refresh
can replace it after validation. These are format and path checks, not a guarantee
of PDF parser safety.

Every newly persisted PDF has exactly one Markdown identity record for its
normalized source URL. An existing `entries/{hash12}.md` is authoritative and
is preserved rather than duplicated. Otherwise persistence creates a
frontmatter-only `pdfs/{hash12}.md` companion using the standard Entry document
format. Companion reads treat the file as untrusted: they reject
unsafe stems, symlinks, nonregular or oversized files, malformed Markdown,
non-HTTP(S) or non-normalized source URLs, nonempty bodies, and URLs that do not
hash back to the filename stem, and conflicting saved local IDs. Missing local IDs
are inferred on read and repaired only through the library writer. The companion is migration evidence, not
authorization to open an arbitrary path. Legacy PDFs without one remain
readable through the existing URL-keyed API. In a writable library with Reading
History enabled, opening a validated legacy PDF can create the standard Entry
companion through the writer. It preserves the saved PDF bytes and gives History
a local identity to reopen.

The trusted `read_stored_pdf` command returns validated bytes for local Blob
presentation. The trusted `open_stored_pdf` command derives and validates the same
file before opening it in the default app; it accepts a source URL, never a local
path. Loader pages cannot invoke either command. Cached reads work in read-only
libraries, while new PDF persistence requires the active library writer.
