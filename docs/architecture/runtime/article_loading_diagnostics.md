# Article loading diagnostics

An article operation has a diagnostic ID shared by the frontend and native load,
extraction, and persistence calls. The error notification's **Details** action
opens the recent record; **Copy Diagnostics** copies its JSON. Technical detail
is copied as plain text, never rendered as HTML or substituted into the normal
user-facing error message.

## Notification lifecycle

The shared error-notification handler queues accepted notifications in arrival order and presents
one toast at a time. Each notification retains its message, severity, and
optional diagnostic ID. Later errors and image/favicon warnings do not replace
the current notification or its Details link. Existing favicon deduplication and
cancellation suppression apply before enqueueing.

Toasts with diagnostics remain until dismissed. Others expire after six seconds
of display, rather than six seconds after enqueueing. Closing the current toast
advances the queue. Opening Details keeps its toast current; closing the dialog
does not dismiss the toast. Clicking outside a toast does not dismiss it.

Every accepted notification also enters the shared [Error Console](../interface/error_console.md).
**Open Error Console** opens its retained group without dismissing the toast.
Console summaries outlive toast dismissal and can outlive the bounded diagnostic
records they reference.

**Reload this page** is in the address bar at every width, except for an article in
Trash. As in Safari, it becomes **Stop loading this page**, with a cross for its icon,
while a page is downloaded to open or reload the article. Reading a saved article offers no stop. The second click
of a double-click is ignored, so it does not stop the reload that the first one
started. An SR-only status reports “Reload in progress…” during a reload.

Saved content stays displayed while a reload retrieves the page, after a stop, and
on retrieval failure, including unsupported replacement downloads. When the
download that opens an article fails or is stopped, Reader shows the summary in place
of the body. Without a summary, it shows the title after a failure, and “Loading
stopped.” after a stop. Reload after a stop opens the article again. In a read-only library, Stop is available
although Reload is not. A stop and navigation both cancel the frontend attempt; its
completion cannot reset a later load or another article's status.

## Address bar progress

`useArticleLoads` tracks each page load for the bar inside the address bar:
downloading a page to open it, **Reload this page**, and **Show original site** until
the page is captured and saved. Reading a saved article is not a page load and shows
no bar.

The bar fills linearly over the **Article load timeout** read when the load starts.
That timeout covers fetching the page, not processing or saving it, so a load can
outlast it; the bar then stays full until the load ends. When a load succeeds or
fails, the bar fills at once, stays full for 100 ms, and disappears. A canceled load
removes it immediately.

A load belongs to its URL. **Show original site** continues after the user moves to
another article, so the bar is hidden there and returns with the article. The bar is
not a live region: the reload status and “Loading…” announce the load.

## Collecting and storing diagnostic records

`src-tauri/src/article_diagnostics.rs` maintains native history and writes diagnostic logs.
Its command adapters live in `src-tauri/src/commands/loader_capture.rs`.
`src/utils/ArticleLoadAttempt.ts` carries an attempt through frontend work;
shared diagnostic payloads live in `src/types.ts`, and the `Platform` interface exposes
`createArticleDiagnostic`, `getArticleDiagnostic`, and `addArticleDiagnosticEvent`.
`ArticleDiagnosticsDialog` owns presentation and copying under `components/dialogs`.

`useContentLoader`, `useArticles`, and `ArticleReader` identify lookup, fetch,
save/readback and reading-pane preparation steps. Loading captured HTML includes
a native extraction step. The processor reports the parse, Readability, image
restoration, sanitization, and Markdown phases with its result. Fresh retries
receive new IDs.

Each record contains an ID, start time, operation mode, and an ordered sequence
of events: elapsed milliseconds at receipt, source, step, outcome, stable reason
code, and bounded technical detail. Outcomes distinguish starts, successes,
warnings, failures, skipped work, and cancellation. Frontend events are queued
in order; elapsed times measure receipt by the native collector, not precise
CPU time inside synchronous extraction.

The load command records native download validation and PDF persistence. The
loader records window construction/policy failures, navigation milestones,
page-reported capture progress, delivery, and image/favicon problems. Image
problems are aggregated by reason with counts. The favicon is requested after the
article is saved, so its events can follow the end of the attempt. A failure is a
warning in the attempt that made the request; articles that shared the request record
nothing. Cancellation ends the matching pending capture
and destroys its loader or processor. Download callbacks do not expose HTTP
response headers.

Native storage errors retain their typed code and available cause chain.
Frontmatter parser fragments and arbitrary JavaScript exception messages are
excluded. Processor failures identify the last phase reached and carry the
`article:processing` code. Unknown frontend errors use a generic code and retain
their step.

The history holds the latest 32 attempts, with at most 128 events per attempt.
On overflow, the first event is retained. Older events are evicted first, except page
milestones and image events; milestones are evicted before image events. The page
milestones are the native `navigation` events `Started` and `Finished` and the loader's
`script`, `page_load`, and `dom_settle`.

Consecutive navigation requests, which can come from any frame, share one event. Its
elapsed time is that of the first request, and its detail gives the count and the time of
the last one. The log records only the first request of each group.

The buffer remains bounded; `droppedEvents` counts omissions. Records are in memory and disappear on restart. Structured
`article_diagnostic` lines also go through the existing native release logger,
whose files are capped at 5 MB, without download evidence. See
[Log lifetime and content](#log-lifetime-and-content). Event logging is capped per attempt after overflow, except terminal
failure/cancellation records.

## Log lifetime and content

Each run writes to its own directory, `~/Library/Logs/xaga/<start>-<pid>` on macOS
and under the application data root's `logs` directory on other platforms. The run
holds a lock in that directory (`src-tauri/src/run_log.rs`).

- A normal shutdown or an app restart deletes the run's directory, including rotated files.
- After a crash or forced quit, the directory stays. The next run keeps the newest
  one and deletes it at its own normal shutdown.
- Startup deletes every other leftover log, including those of versions that shared
  one `Xaga.log`. A directory whose lock is held belongs to a running process and stays.

Log messages name the operation and the kind of failure, using a stable error code
where there is one. They must not contain article, Feed, or bookmark addresses,
titles, or article IDs. Errors shown to the user can still name the Feed or bookmark.
Use `FeedError::log_summary()` or an error's `code()` instead of its `Display` text.
`run_log::redact` also removes addresses and IDs from every line written to the file,
as a safeguard for messages from dependencies.

## Start of the capture

The capture script starts waiting for the page to settle at the first of two signals:
the page's `load` event, or WebKit's report that the page finished, which is the native
`navigation` event with the detail `Finished`. Each document starts the wait once. The
page's scripts can keep `load` from arriving, for example by opening a child frame's
document and never closing it.

`page_load` records that the capture script received either signal. It does not establish
that the `load` event fired. The script ignores a report for another address, or one that
arrives while its document is still being parsed, because the window can have moved to
another page. A page that sends neither signal is captured at the article load timeout.

## Article image capture

Xaga saves the images that WebKit has already downloaded for the page. It reads them
from a WebKit web archive when it takes the snapshot, both normally and at the article
load timeout. See [Article images](../security/fetching_remote_content.md#article-images).

Native `image_capture` events record `image:enabled` or `image:disabled` for the
loader's preference snapshot. `image:attempted` gives the number of image addresses on
the page. `image:captured`, `image:not-downloaded`, `image:not-image`, and
`image:size-limit` give the count of each result. `image:unavailable` means that Xaga
could not read the archive, and saves the article without images. The loader reports
`image:no-candidates`, `image:disabled`, and `image:pdf` when there is nothing to read.
These image events are preferentially retained in the bounded diagnostic buffer. They do
not track the publisher page's own image requests. Frontend `images` success still
describes extraction, not a network download.

After the timeout, the page has three seconds to deliver its snapshot. Two of them are
the limit for reading its images. If native code is still receiving a capture at the
timeout, the page does not send another one unless native code does not use the first.

The preference and its persistence semantics are documented in
[Handling persisted content](../security/handling_persisted_content.md). Favicon
acquisition is separate; these body-image decision codes do not establish
whether favicon acquisition was attempted.

## Network attribution

Each native article load gets a scoped loopback proxy listener built from the
same `ProxyConfig` as the shared proxy. Policy handles are shared, so current
HTTP/CONNECT settings and the existing resolve/validate/pin rules still apply.
The loader and its native downloads use this listener. No diagnostic ID or extra header is
sent to the publisher. Proxy events are attributed by listener ownership, never
by comparing hostnames or timestamps from concurrent loads.

The proxy reports invalid requests, local hostname refusal, blocked addresses,
DNS failure, disallowed CONNECT ports, disabled plaintext HTTP, connection
failure, and I/O errors. Its observer contains no orchestration or storage;
the command layer attaches the diagnostic collector. Dropping the scoped proxy
closes its listener and active tunnels. A visible loader retains
it until its window is destroyed.

A proxy event belongs to the attempt, but can concern a subresource. It is not
proof that the article's main document failed. HTTPS tunnels remain opaque: the
proxy cannot report their HTTP status, TLS diagnosis, or redirect chain.

## Trust and privacy

The normal trusted-window command policy protects history read/write commands.
The separate `add_loader_diagnostic_event` command accepts only fixed milestone/reason
vocabulary and a bounded count. Identity comes from the invoking loader window;
remote content cannot choose another attempt ID. At most 64 such events are
accepted for a pending loader. HTML/image capture callbacks also bind their
request ID to that window before consuming pending state.

Page-reported milestones are explicitly marked `source: loader`: the remote
page can forge them, and they are not security evidence. Native/proxy observations
remain separate. General events exclude HTML, PDF bytes, image data, cookies, headers,
and raw URLs. Native download evidence is the explicit exception described below. URL-bearing tokens in native exception text are removed; strings
are length-limited and control characters stripped. Frontend diagnostics accept
codes rather than raw exception text, and stored frontmatter parse errors are
classified without including their source fragments.

## Observation limits

The installed Tauri/Wry integration exposes navigation and page-load milestones,
but no application callback carrying WebKit provisional-navigation errors.
Diagnostics do not replace WebKit's navigation delegate. A timeout records the
wait that expired and the last observed milestone; the underlying browser cause
is explicitly unknown unless independent evidence was collected. Navigation
callbacks are not treated as a verified redirect chain. The exception is the count
before the first page starts loading: a load that exceeds the
[redirect cap](../security/fetching_remote_content.md#loader-redirect-cap) ends with
`article:too-many-redirects`. A favicon request over the cap records that code as
a warning. Neither record names the addresses.

A successful `render` step means reading pane HTML/blob preparation succeeded. It does
not establish successful painting or decoding inside WebKit's built-in PDF
viewer. Subsequent visible-browser HTML extraction starts a separate attempt;
page-script milestones are collected only while the load's request is pending.
A visible load can record a failed `readability` step and still succeed, because it
[waits for the window's next page](../security/fetching_remote_content.md#visible-loader-wait-for-the-article).
Native navigation observations remain associated with that browser's original
attempt. When a diagnostic ID is present, frontend load and image-recovery
cancellation also calls `cancel_article_load`: it marks the attempt cancelled,
removes its pending captures, and destroys the matching loaders. Results already
delivered are not retracted. Late native validation results require a live
pending request before they can be delivered.

## Verification

Frontend tests cover extraction failure, code-only reporting, cancellation,
concurrent-attempt isolation, unavailable diagnostic transport, and image-timeout
reporting. Native tests cover retention/redaction. Proxy tests exercise independent observers with real policy
refusals and scoped-listener/tunnel cleanup. Socket tests need permission to bind
local test listeners.

The native `loader_lifecycle_webview` harness additionally verifies cancellation
at three capture/download stages alongside independent loads, concurrent favicon
success, rejection and timeout, and warning attribution. It checks window, session, pending-request, proxy-listener and staging
cleanup. See the [native lifecycle coverage and its limits](../security/fetching_remote_content.md#native-loader-lifecycle-verification).

Native browser behavior must be smoke-tested in a bundled build, following
[fetching remote content](../security/fetching_remote_content.md): test an invalid
URL, blocked local target, unavailable server, stalled page, favicon failure,
PDF download, and a visible loader. Verify that the notification's copied record and
the log of the running app agree, apart from download evidence. A development-server run does not establish bundled
WebKit behavior.

## Download evidence

Article loaders override Wry's default acceptance with native checks of the pending
request. The first download of a favicon request is accepted into private
temporary storage and must pass image-byte validation before entering existing
persistence. Downloads without a pending request and additional downloads are rejected.
The callback URL may be redirected and does not establish the initiating frame.
Diagnostic collection makes no extra
network requests. `article:download-accepted` records transport acceptance, not
validation or persistence success; `download_validation` and `favicon` record
processing. A failed download or rejected favicon ends the request with a favicon
warning.

`download_requested` events include a structured `download` object: native loader
label, original article URL, current webview URL (if available), download URL,
and proposed local destination. `download_finished` records any runtime completion
callback, including its success flag and optional path. A completion callback is
not guaranteed after rejection; on macOS its path can be absent. The current
webview URL is context, not proof of the initiating frame or redirect chain.
Tauri does not expose response headers, MIME type, HTTP status, the initiator,
or a cancellation error through this callback. These must not be inferred.

This evidence appears in Copy Diagnostics and stays in memory. The log records the
`download_requested` and `article:download-rejected` events with their attempt ID, without
the evidence, because it names the article. The event count limit above still applies. Individual evidence fields
are limited to 4096 characters and control characters removed. HTTP(S) URL
credentials and fragments are removed; other schemes are omitted entirely.
Paths and query parameters are retained to identify the resource, so reports
can contain sensitive tokens or filenames. Review before sharing.
The diagnostics dialog displays a reminder when download evidence is present.

## Favicon notifications

A failed favicon request shows no notification. It is recorded only in the attempt.

When a saved icon reference is remote or its local bytes cannot be read, the
warning is: “The site icon couldn’t be loaded. Reloading the article will also
retry loading its icon.” No reference alone is not treated as a load failure.
Remote references remain excluded from toolbar image sources. Notifications
are deduplicated by article URL for the lifetime of the error-notification provider
(the app session); the first warning is retained for that URL. These warnings
make no claim about article availability or the validity of its content.

Download diagnostics leave `currentUrl` null. A navigation can become a download
before WebKit commits a document URL, and Wry 0.57's `url()` getter unwraps that
absent value. The callback records the native download URL and original source
URL without querying the webview's current URL.

## Trusted UI network refusals

Trusted UI proxy observers use the same bounded diagnostic store and
serialized error shape as other application errors. `app:error` is targeted to
the corresponding webview window; `ErrorSinkProvider` is mounted in Main,
Settings, and the Error Console. An optional `diagnosticId` gives the existing
error toast its
Details action. No proxy-specific UI event payload is used.

`take_ui_errors` drains up to eight retained notifications for the invoking
trusted window, covering errors before its listener is installed. The frontend
subscribes before draining and deduplicates by diagnostic ID. A new native
window clears retained notifications from its previous instance. A burst of
refusals shares a diagnostic record and produces one notification, with a new
record after a one-second idle interval. Records use `main-network`, `settings-network`, or
`error-console-network` as their mode; this grouping does not establish which
article, frame, or element initiated a request. Details contain destination
host and port, without URL paths, query strings, or response bodies.
