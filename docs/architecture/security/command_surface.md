# The Tauri command surface: every registered command is webview-callable

Xaga uses Tauri capabilities and native command checks to restrict invocations
from webviews. Article capture receives page-controlled content even when its
caller is Xaga's capture script.

See [API boundaries](../runtime/layer_ownership.md#api-boundaries) for how the UI
reaches the native layer.

## Xaga invoke policy

Tauri 2.12 enforces capability checks for custom commands from remote origins before Xaga's invoke handler runs. `src-tauri/command_registry.json` is the single registration and classification source. `build.rs` generates the handler expression, native command lists, and application permissions in `OUT_DIR`; duplicate command names fail the build. `capabilities/loader.json` grants only loader callbacks to HTTP/HTTPS origins in `loader-*` windows; `capabilities/trusted-ui.json` grants application commands only to local `main`, `settings`, and `error-console` windows. Neither grants remote pages access to application commands. Rust still checks the window label and library-write permission after Tauri’s capability check. It rejects unknown commands even in trusted windows.

On macOS, the loader’s capture script and its WebKit message handler run in
WebKit’s default client world. The handler accepts requests from HTTP and HTTPS
main frames and dispatches only commands in the loader classification. It uses
the native frame URL for the Tauri capability check and adds a private
authorization value on the Rust side. The Xaga invoke gate requires this value
for loader commands, including when the call arrives through the page-visible
Tauri bridge. Publisher JavaScript can still observe Tauri’s initialization
objects and attempt calls through its regular IPC surface. It cannot access the
isolated handler or supply the private authorization value. On other platforms,
loader callbacks use the existing Tauri bridge and window-label policy.

Add or remove a command in the registry, not generated files or a separate handler list. Review its classification and, independently, whether it belongs in the library-write check. `src-tauri/tests/loader_acl.rs` exercises every registered command and an unknown command across loader, trusted, and unknown windows, with HTTP, HTTPS, app-local, file, and data origins. It tests Tauri's ACL alone and in combination with the production window-label check. A separate assertion lists the six reviewed loader callbacks; expanding the loader command allowlist requires an explicit test change. An empty loader capability blocks capture and diagnostic IPC, producing a timeout even when navigation finishes successfully.

## Loader callback ownership

Native loader creation registers the original source URL against its window label in `LoaderSessions`; destruction removes it. This session outlives the first capture for visible loaders. `loader_will_unload`, `loader_page_loaded`, and `capture_and_close_loader` require a registered invoking window, read its current URL from the native webview, and refuse non-HTTP(S) locations. They accept no target label or attribution URL from JavaScript. The close callback closes only its invoking window and computes `samePage` from the native original and current URLs. HTML and other captured content remain untrusted and follow the normal sanitization path; native attribution does not establish the truth of page-supplied content.

`receive_html` and `receive_image` retain their invoking-window/request-ID ownership checks. Loader diagnostics derive the request ID from the invoking window. Callback regression tests supply forged identity fields and verify native attribution and rejection after session removal; these tests use Tauri's mock runtime and do not replace a native webview smoke test.

The local `article_processor-*` webview has only
`read_processor_capture`, `receive_processed_article`, and `receive_sanitized_feed`.
Each window handles one page capture or the HTML of one fetched Feed. Rust uses the
invoking label to associate its calls with that pending request. The input can be read
once, and one result is accepted, only after that read. No callback accepts
a destination label or a capture ID. Completion, cancellation, and timeout
remove the pending request. The processor cannot call loader or trusted UI
commands. See [capture processing](handling_remote_content.md#processing-capture--markdown).

Invoke commands that work with files derive paths from Xaga state, such as
`library_dir`, `{hash12}` filenames, and the settings path. For import and
export, Rust passes the native dialog's selected file directly to the native
operation. Xaga's invoke surface accepts no user-selected disk paths.

## PDF lookup, opening, and cancellation

The trusted UI calls `read_stored_pdf_by_id` when it has an Entry, including
when a list row leaves the reference unknown. Rust selects the Entry by ID,
reads its Markdown, checks its resource reference, and validates the bytes.
`read_stored_pdf` keeps the URL lookup for a route without an Entry.
`open_stored_pdf` uses the same lookup and validates the bytes again before
opening. The renderer supplies an Entry ID or source URL. `cancel_article_load`
is also trusted-only: it cancels the diagnostic attempt, removes matching pending
captures, and destroys their loader windows. The six remote loader callbacks do
not gain access to these operations. PDF writes occur inside `load_article` using
the writer captured with the active library; no writer means a read-only error.

`mark_entries_read` is a trusted-UI library write that takes a list of Entry IDs
from its caller. Each ID goes through the same validation and library-relative
lookup as `mark_entry_read`; an ID that is unsafe or names no Entry is returned
as a failure. It accepts no paths, and a caller can mark read only the Entries it
could mark one at a time. `clear_imported` takes the same list with the same checks, and
removes only the import date of each Entry.

## Where native file operations live

User-supplied-path operations live in `src-tauri/src/native/` as plain `pub(crate)` functions, not `#[tauri::command]`s. The menu handler opens the file dialog in Rust (`native::*_dialog`) and calls them directly; none are on the invoke surface, so no path is ever taken from the webview. Two commands start such an operation: [`start_library_upgrade`](#explicit-library-upgrade), and `export_tagged_articles`, because the interface knows which Tag is open. `export_tagged_articles` accepts only a Tag ID, checks it against the registry, and opens the save dialog in Rust. The user's choice in that dialog authorizes the write, and the path is neither accepted from nor returned to the webview. Completion is reported to the frontend by event (`feeds:imported`, `feeds:exported`, `bookmarks:imported`, `bookmarks:exported`) carrying `{ result?, error? }` — the result on success, the error on failure. Feed and bookmark OPML/HTML import/export are the operations that live here.

Use `native/` for app-shell operations that act on a resource selected through native controls, rather than exposing that resource selection through `commands/`.

## Review new commands for caller-controlled access

Do not route import/export through JavaScript merely to match other operations. Before registering a command, check whether an argument lets its caller choose a file or other resource the backend would access without independent validation. Paths, URLs used directly as output paths, and unchecked identifiers can grant that access. Keep operations requiring native resource selection in `src-tauri/src/native/`.

## Error Console history

`retain_error_notification`, `read_error_console`, and `open_error_console` are
trusted-UI commands for process-local history. They accept no filesystem path,
perform no library writes, and remain available when library compatibility blocks opening.
The native window constructor applies the existing UI proxy, WebKit policy,
download refusal, and new-window refusal before loading the local application.
Remote loaders cannot access these commands. See [Error Console](../interface/error_console.md).

## UI error delivery

`take_ui_errors` is a trusted-UI command. It takes no window label from
JavaScript: the invoking native window determines which notification queue is
drained. Remote loader capabilities do not include it. Live `app:error` events
are likewise targeted to the originating trusted webview window.

`recover_entry_images` is trusted-UI-only. Its image URLs authorize isolated
network acquisition, not caller-selected filesystem writes. Entry IDs and URL
hashes derive persistence paths. The command checks the library writer before
acquisition and skips recovery in read-only mode; the writer operation rechecks
the targeted content snapshot before committing. `receive_image` is a loader
callback only, validates bytes, and never writes to the library itself.

## Explicit library upgrade

`start_library_upgrade` accepts a path only as an expected-selection check. It
compares it with the native selected library and uses that native path for all
operations; a renderer cannot select a different filesystem target. For a backup, it
opens a folder picker in Rust, and the chosen path is neither accepted from nor
returned to the webview. This trusted
command deliberately bypasses the ordinary read-only write refusal, reserves one
conversion, requires absence of a runtime writer, acquires the library lock and
rechecks the manifest. Normal write commands remain refused. The frontend requires
explicit confirmation; native status and ownership checks remain authoritative.
`restart_after_library_upgrade` requires a completed operation and matching
manifest, persists the selected reopening path through account settings, drains
the writer and reports successor-spawn failure. Loader windows cannot invoke any
of these commands.
