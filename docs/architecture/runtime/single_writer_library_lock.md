# Single-Writer Library Lock — the Two Runtime Modes

**At most one participating process may write to a library. An exclusive advisory
file lock protects both entity files and LanceDB. The app opens read-write only
when its library version permits writing and it acquires the lock; otherwise it
opens read-only.**

## The mechanism

The exclusive `flock` on `<library>/.xaga/xaga.lock` is acquired by `acquire_lock`
(`crates/xaga-core/src/library.rs`), which finds the file through the internal directory of a
[`LibraryLocation`](../library/library_layout.md#library-location). `FileLock` ties it to an open handle, so the
OS releases it when the handle closes, including after a crash or forced exit.
A lock file remaining on disk does not require cleanup.

iOS can end an app that holds a file lock while it is suspended, so there `FileLock`
records the locked files inside the process instead (`in_process` in
`crates/xaga-core/src/fs.rs`). Only one process runs Xaga on the app's Documents folder.

A completed library version matching the app is required before attempting the
lock. Missing, different, or incomplete metadata selects read-only mode;
unreadable metadata also reports its error. In read-write mode, `LibraryHandle`
contains both the library location and a `LibraryWriter` owning the lock. Read-only
mode has no writer. `is_library_read_only()` checks `writer.is_none()`
(`src-tauri/src/lib.rs`), rather than a separately stored mode flag. The Rust
accessor, Tauri command, `library:mode-changed` event payload, and frontend hook
use the same name (`src/hooks/useLibraryReadOnly.tsx`).

## Who takes it, and when

- **App startup:** resolves the library and checks its version before commands
  can run. Acquiring the lock selects read-write mode; failure selects read-only.
- **Library switch:** `set_library` closes the open library and opens another in the
  same process. See [Library switch](#library-switch).
- **`LibraryWriter`:** `LibraryWriter::start(location, lock)` owns the lock and handles
  runtime `.md` writes (`crates/xaga-core/src/library_writer/mod.rs`). Restart
  and shutdown drain it before releasing its shared lock hold. Retained command
  handles refuse new writes and do not keep the lock held after shutdown.
- **`EmbeddingService`:** receives a shared `Arc` of the writer’s lock through
  `writer.lock()` and retains it for the service’s lifetime. The service runs
  only read-write and owns LanceDB writes, recovery, and the embedding queue.
  Both it and the writer must release their references before the lock is freed.
- **Main window focus:** may release a lost lock or acquire one in the running
  instance. See [Write ownership checks on focus](#write-ownership-checks-on-focus).
- **CLI writes:** use `require_write_lock`, failing immediately if another process
  holds the lock (`crates/xaga-cli/src/cmd/embeddings.rs`). Either the app or CLI
  may acquire the lock first.

## Library switch

`library_switch::switch` replaces the open library without restarting Xaga
(`src-tauri/src/library_switch.rs`):

1. It checks that this version can open the target. An empty folder becomes a
   new library first. Until step 4, any failure leaves the open library as it
   was and shows the reason.
2. It sets `library_switching`, which shows **Opening library…** and refuses library
   commands until the new page loads.
3. It waits for the commands that are running. Each async command that uses the library
   holds a `LibraryUse`, so none starts in one library and saves in the next.
   `scripts/library-use.test.mjs` finds commands without one. The wait includes a Feed
   refresh, up to its time limit. An article loading in a website window does not
   delay the switch; its window closes and nothing is saved.
4. It saves the choice, then shuts down the embedding service, drains the writer, and
   releases the lock of the old library.
5. It opens the new library as startup does. Without the lock, it opens read-only.
6. It closes the Settings window and replaces the page in the main window, so nothing
   read from the old library remains on screen.

`library_uses` is taken before `indexing_transition`, because commands that hold a
`LibraryUse` can wait for that transition.

iOS moves the app's folder between launches, so it saves the library's folder name
instead of its path. `Info.ios.plist` shows the app's Documents folder in the Files app and in
Finder. `list_copied_libraries` lists every visible folder there and says whether it is a
library, empty, or something else, so that a folder that cannot be opened is not silently
missing. `set_library` accepts only a name directly inside that folder.

## iOS

iOS opens a library for writing under the same rules as macOS. These differ:

- **Suspension:** when the user leaves Xaga, it asks iOS for up to 20 seconds to finish
  saving (`saving_time` in `src-tauri/src/mobile.rs`). A save that is cut off leaves the
  previous file whole, and startup recovery repairs the index.
- **Return:** the main window's focus event checks write ownership, because the user can
  replace the library from the Files app or a Mac while Xaga is suspended.
- **Unavailable commands:** `DESKTOP_ONLY_COMMANDS` fail with `app:unavailable-on-ios`.
  `load_one` also refuses every website window, because a webview on iOS would connect
  directly instead of through Xaga's [network proxy](../security/fetching_remote_content.md).
- **Library options:** the button in the Sidebar header stays when the library is
  writable, because iOS has no menu from which to open another library.

Xaga does not combine copies. If a library changes on both the device and a Mac, copying
one over the other loses the changes in the one that is replaced.

## Write ownership checks on focus

The main window's focus event rechecks ownership in the running instance
(`src-tauri/src/write_ownership.rs`). It does not poll or prompt. A focus is
skipped while startup is loading or its read-only choice is pending, during an
explicit upgrade or library switch, after an upgrade that awaits restart, during
shutdown, and while another indexing or ownership transition runs. These
transitions share `indexing_transition`.

### Writable instance

Xaga compares the held lock file's device and inode with the file now at
`.xaga/xaga.lock`. A match keeps the handle. A mismatch or a missing file means
ownership is lost:

1. Remove the writer from `LibraryHandle`, so new commands are refused.
2. Abort the writer. New and queued writes of both tiers fail with
   `writer:ownership-lost`. Ordinary shutdown with a valid lock still drains.
3. Shut down the embedding service, dropping its queued jobs, and reopen the
   index read-only.
4. Publish `library:mode-changed` and update write controls and the import menu.

Running operations stop at their next commit. Each `WriteToken` carries the
writer's `Ownership`, and persistence checks it before every live rename,
removal, and hard link. Staged files are discarded instead of published. The
service's database handle holds `Ownership` alone, which can refuse a mutation
but cannot authorize a file write. A
filesystem or LanceDB operation already submitted may finish. Committed changes
remain for recovery.

A commit added without this check would not be refused. New persistence
mutations must call `WriteToken::ensure_owned` or write through
`fs::write_atomic_async`, `fs::write_library_file`, or `fs::write_markdown_async`.

### Read-only instance

Focus may acquire ownership only if the `LibraryStatus` cause at startup was
`LockUnavailable`, or this instance later lost ownership. An instance opened
read-only for a format cause must reopen the library, even if another process
has since made the manifest compatible.

An eligible instance checks compatibility and makes one nonblocking attempt,
rechecking compatibility under the lock. With indexing on, it waits for a loaded
model before attempting. It then resumes pending Empty Trash work, starts the
writer and embedding service, and runs recovery before admitting writes. Vector
computation may continue afterward. If any step fails, including a recovery walk
that could not read a source, Xaga stops the new services, releases the lock,
and stays read-only. With indexing off, it needs only the writer and opens no
index.

### Limits

The lock is advisory and the check runs only on focus. Replacing or removing the
lock file lets another process acquire a lock while this one still writes, until
the next focus detects it. Nothing coordinates a check with a commit that is
already being submitted.

## What read-only means

- The IPC check rejects library-writing commands with typed `E_READ_ONLY` errors.
  Add new write commands to `WRITE_COMMANDS` beside `is_invoke_allowed`
  (`src-tauri/src/commands/mod.rs`). This list supplies the early rejection and
  frontend control list. Independently, `require_writer` rejects access when no
  writer exists.
- `read_article` skips its incidental mark-read write. The article can be read
  without changing its unread status.
- The frontend reads the mode through `is_library_read_only` and
  `library:mode-changed`, shows a read-only badge, and disables write controls.
  Controls stay disabled until the initial mode arrives; a newer event takes
  precedence over an older command response. Feed/article refresh, read-status
  actions, Mark All Read, annotation mutations, and Feed/Topic form writes explain
  their unavailability. Annotation text and collection details remain inspectable.
  Native imports start disabled and are enabled only after writer acquisition;
  export, library switching, settings, sorting, and navigation remain available.
  Failed form saves remain open, and annotation color/removal changes wait for
  persistence before changing highlights. Residual refused writes use the shared
  error surface.
- File reads, search, and lists remain available. `EmbeddingsDb::open_readonly`
  opens an existing table without creating or migrating it. `open_writer` requires
  the library lock, which is retained across asynchronous mutations.

## In-process write serialization

The process lock excludes other writers. `LibraryWriter` separately coordinates
concurrent operations inside its process. Each file has a lane: a queue that runs
the complete read-modify-write operation serially. Different files can run in
parallel. Without this serialization, two Annotation edits could read the same
old Article and overwrite each other. Recovery cannot restore user content lost
from the source file.

- **Tiers:** `library_writer::Tier` distinguishes Interactive user actions
  (annotations, tag toggles, Topic edits, bookmark import) from Regular feed
  writes. Interactive is serviced first. It must also finish during shutdown,
  because its user-authored content may exist only in the queue. Regular backlog
  may be dropped; admit only content that can be recreated from its source.
- **Shutdown:** `drain_and_release_writer` drains Interactive backlog, rejects
  queued Regular work with `ShuttingDown`, and waits for in-flight writes before
  releasing the writer's lock hold. Concurrent shutdown callers wait for the same
  drain and task joins. The `shutting_down` flag rejects
  late submissions immediately rather than leaving them in an unserviced queue.
- **Gradual multi-file actions:** Mark All Read submits its writes a few at a
  time. It holds `LibraryWriter::defer_shutdown` while saving, so quitting or
  switching libraries finishes saving every requested Entry before the writer
  drains. Loss of write ownership does not wait for it.
- **Application termination:** main-window close hides the window and claims the
  same termination coordinator as Quit and the restart after an upgrade. Repeated
  close/quit requests cannot exit while that coordinator is running. Startup
  initialization finishes first if it holds a writer; then the embedding service
  shuts down, then `drain_and_release_writer` drains and releases the writer.
  Only afterward may the process exit or start its successor. Read-only close
  cancels pending model initialization without creating a writer. Signals use
  the same coordination but always exit instead of honoring a restart outcome.
- **Database work:** the writer serializes `.md` writes; `EmbeddingService`
  serializes LanceDB writes. Commands wait for the file write before queuing
  index updates. The files remain authoritative.
- **Feeds:** fetch outside the file lane. Create each new Entry in its own lane
  only if absent, preventing a second feed or user edit from being overwritten.
  Wait for all Entry writes before saving the feed’s `.atom` file in its lane.
  Refresh uses `require_exists` in that lane so a feed deleted during fetch is
  not recreated. That check and write serialize with `delete_feed`; `add_feed`
  writes unconditionally because it creates the feed.
- **Compile-time enforcement:** persistence write functions at `pub(crate)`
  require `WriteToken` or `&WriteToken`. Its constructor is private to
  `library_writer` and runs at `start` after lock acquisition. Other in-crate
  code cannot obtain a token to bypass the writer. Persistence unit tests can use
  the test-only `WriteToken::for_test()`.

## Known limits

- A command passing the initial read-only check still obtains its writer through
  `require_writer`. If shutdown starts before submission, the writer rejects it
  through `shutting_down`; it cannot write after releasing the lock.
- The lock coordinates participating Xaga processes only. External editors such
  as Obsidian do not acquire it. Their changes are reconciled by startup recovery,
  not coordinated live.

## LanceDB write paths

The process lock restricts database updates to one process. During normal operation, LanceDB has two permitted producers: command handlers, which apply saved user actions, and recovery, which reconciles the database with files. Adding another runtime database write path violates this rule. Explicit library upgrades use the shared core converter under the exclusive library lock, with ordinary runtime writers absent. This migration boundary reconciles derived rows from authoritative files before completing the manifest. The app and the CLI call the same implementation, but the CLI [refuses a library older than 0.37](../library/library_version.md#sanitized-feed-data-and-escaped-user-text-in-037).

Within that process, file lanes prevent lost updates and the embedding service
serializes database writes. See [Data ownership and derived indexes](../library/library_layout.md#data-ownership-and-derived-indexes)
for the authoritative inputs.

## Relation to the other rules

`write_atomic_async` uses a temporary file and atomic rename
(`crates/xaga-core/src/fs.rs`). Readers see a complete old or new file rather
than partially written bytes; a crash before replacement leaves the old file.

Entry and Topic Markdown saves compare the destination with the bytes used to
prepare the save, after syncing the temporary file and immediately before
renaming it. A changed, removed, or newly created destination causes the save
to fail. This also applies to annotation edits and Entry records stored as PDF
companions. Article refresh retains its original snapshot through image and
favicon staging. A rejected save does not submit an index update for the
rejected change. The app reloads the affected open view from saved content and
reports the conflict. Startup recovery still reconciles external edits with
the index.

An external editor that does not participate in Xaga’s locking can still write
between the final comparison and the rename. Atomic replacement prevents
partial reads but cannot close that race.

### URL-associated PDFs

`LibraryWriter::save_pdf` serializes PDF and Entry-format companion writes in
the normalized URL's entry lane, alongside Markdown operations. Validation
precedes mutation; a missing companion is atomically created before the PDF.
An existing canonical Entry remains untouched and suppresses creation of a
duplicate companion. Successful HTML Markdown saves remove the associated PDF
before a redundant companion in that
lane; it retains a selected Markdown source under `pdfs/`. PDF saves preserve
existing article content and annotations in either Entry location. A newly
downloaded PDF requires the library writer, while validated local reads do not
require write ownership.

### Explicit shared library converter

The shared converter, called by the app and `xaga-cli library upgrade`, is an explicit exception to the runtime writer lane
requirement. The caller holds the exclusive library lock through the optional app
backup, conversion, and cache reconciliation. The converter runs file conversions
sequentially and commits each file
with fsync and atomic replacement. All migration-specific rules and direct cache
updates live in core’s library converter. App submission reserves the operation
before spawning; concurrent submissions and library switching are refused while
it runs. The read-only app acquires a separate exclusive lock for conversion,
without creating a runtime writer or enabling ordinary write commands. Existing
readers remain possible, so the confirmation tells users to close library users. See the
[upgrade contract](../../library_upgrade.md) and [crash ordering](crash_consistency.md#article-reading-state-and-explicit-library-upgrades).

### Favorites

The library writer also owns `favorites.yaml`. Every favorite mutation, regardless of target
type, uses the same Interactive lane and atomically replaces the complete store.
It drains at shutdown. Changing a favorite never writes entry tags, Topic tags, or Feed
categories. Generic `set_favorite` and the existing entity favorite commands all pass the
central read-only check and require a writer. The offline converter holds the
library lock while committing central membership before stripping legacy markers;
its migration-specific file writes belong to the shared core converter.

### Library version manifest

Core owns `library.yaml` and its atomic read/write API. The app compares this
library's stored major/minor with the running app's major/minor before constructing
the main webview or starting the writer/service. Empty directories are initialized
at the app version under the library lock. An empty directory may already hold the lock
file and the [account files](../library/library_version.md) that startup writes to the
default library's directory. Existing unversioned content and
libraries at version 0.17 or earlier are blocked from opening. The existing read-only command check and controls apply
regardless of whether the cause is a version state or lock contention. An absent
cache is not created by read-only opening. Explicit app and CLI migrations hold
the library lock and call the core manifest API before conversion and after
successful reconciliation. See [library version](../library/library_version.md).
