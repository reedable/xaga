# Error Console

The Error Console retains notifications accepted by `ErrorSinkProvider` in Main,
Settings, and the console itself. Cancellation suppression and favicon
suppression run before retention. This does not expand which failures produce
notifications. Toast ordering, expiration, dismissal, and existing Details
behavior remain independent of history.

Failed background reads of the library index share a cause. While one of their
notifications waits or is shown, later ones add none, but history retains each failure.
See [Index access](../runtime/index_access.md#what-the-ui-shows).

## Shared session state

`src-tauri/src/error_console.rs` owns one in-memory history for the Xaga process.
Closing any window does not discard it. Restarting Xaga starts with empty
history; notification payloads are not written to disk by the console.

Each group holds the latest message, severity, operation, target, technical
information, and available diagnostic or Feed failure reference, plus an
occurrence count and first/last occurrence times. A new occurrence replaces the
previous payload rather than accumulating occurrence records.

Groups match error code, operation, and target. When operation or target is
unknown, the message must match too. SHA-256 of the complete identity bounds the
stored key before display fields are shortened. The native adapter carries the
command and existing entity identifiers into command failures; article attempts
carry the operation and article URL or Entry ID. Missing metadata remains unknown.

History retains at most 500 groups and 5 MiB of serialized group payload,
including JSON escaping. The least recently occurring groups are evicted first.
Individual text fields retain at most 64 KiB at a UTF-8 boundary; a Feed failure
payload over 64 KiB is omitted. The group indicates omitted or shortened data.
This also bounds a single oversized notification. Repeated oversized identities
still group together. Technical detail is available for copying as JSON, never
rendered as HTML or substituted into the user-facing message.

## Window and actions

**View → Error Console** opens or focuses the single `error-console` window.
Every toast also has **Open Error Console**. A toast selects its retained group;
if that group was evicted, the console opens without a selection. A refresh
notification containing multiple failed Feeds opens without selecting an
arbitrary Feed. History stores a group per failed Feed, while the toast's
existing Details action continues to show the complete batch.

The console shows each group's affected target, count, and first/last times.
Details uses the existing article diagnostic or Feed failure presentation.
Article diagnostic retention remains separate: an expired diagnostic record
leaves the error summary available, and the dialog reports that no recent
record is available. Read responses carry a revision so an earlier response
cannot replace newer history or selection.

`src-tauri/src/desktop/error_console_window.rs` opens the window. It applies the
shared UI proxy and WebKit configuration before construction. The trusted command policy permits the local console alongside
Main and Settings; remote loader windows cannot retain, read, or open console
history. Session diagnostics remain available when library compatibility
blocks ordinary library commands. Network enforcement limits remain those
[documented for trusted UI windows](../security/fetching_remote_content.md#main-and-settings-network-policy).

## Verification

Native unit tests cover grouping, missing metadata, replacement of details,
recency eviction, both limits, oversized UTF-8 payloads, and empty fresh state.
`error_console_window` uses isolated application state and a blank local page to
exercise production menu/window creation, reuse, targeted updates, real history
IPC, selection, destruction, and reopening. It does not open account settings or
a user library. The ACL matrix covers the console's local origin and rejection
of remote origins.

Browser tests use the existing capture platform and production console component
to check Feed details, repeated errors, selection, close/reopen behavior, session
reset, and both themes. Capture presents the console in a dialog while retaining
the underlying application. Native window ownership and IPC are verified by the
native fixture rather than inferred from that dialog.
