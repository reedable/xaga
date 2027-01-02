# Crash Consistency: write ordering, checkpoints, and recovery

## The coverage model

- **Graceful shutdown:** biased `select!` in the embedding service’s `run_loop`
  accepts `Shutdown` between processing iterations. Inline work within an
  iteration completes before that handling; queued work is dropped rather than
  drained (`crates/xaga-core/src/embeddings/service.rs`).
- **Hard kill or crash:** execution can stop between any two commits, including
  inside an iteration. Cooperative shutdown handling does not protect it.

- **Lost write ownership:** a multi-step write stops at its next commit, leaving
  the same states a crash between commits can leave. See
  [Write ownership checks on focus](single_writer_library_lock.md#write-ownership-checks-on-focus).

Recovery rebuilds dropped or partially applied derived work from source files on
the next run.

## Instances

- **Entry `.md` before feed `.atom`:** `commit_via_writer` waits for each Entry’s
  lane before writing the feed lane (`crates/xaga-core/src/persistence/feeds.rs`).
  A crash between them leaves saved content not yet listed in the feed. The next
  refresh restores membership from the live feed and skips existing Entry files.
  Reversing the order could leave membership whose content was never saved.
- **Manual Topic migration:** The explicit upgrade persists the tag registry
  before patching article and annotation assignments. Retrying uses the same
  tag identities and keeps existing assignments. Topic Markdown remains the
  source of the legacy associations during conversion.
- **Annotation color replacement:** `replace_annotation` assigns a new ID when
  color changes. One atomic frontmatter write removes the old Annotation and adds
  its replacement, so a crash cannot leave only the removal. The changed ID set
  lets existing comparisons detect unfinished database work (`annotations_differ`
  and the `items` check in `reconcile_entry`). Keeping the same ID would evade
  those checks because the Entry checksum excludes Annotation data.
  `EntryError::ColorChangeRequiresReplace` refuses that path. `reconcile_annotations`
  transfers the vector and `topics` from the old same-checksum row, avoiding
  unnecessary embedding (`crates/xaga-core/src/persistence/articles.rs`).
- **Compare all cached entity checksums:** recovery covers Entries, Topics,
  Feeds, and Annotations. It processes an Article if its Entry needs embedding
  or an Annotation differs by ID, checksum, or pending vector. Comparisons use
  one metadata map loaded before the file walk, not a query per Entry
  (`crates/xaga-core/src/recovery/embeddings.rs`). Annotation checksum comparison
  detects comment edits that retain the ID and do not affect the Entry checksum.
  The checks cover content, ID changes, missing vectors, and membership
  checkpoints. Topic edits refresh the Topic vector when the embedding input changes.
- **Topic scoring record:** a Topic’s record in `topic-records.json` says that every row is scored
  against its current vector and threshold. It is removed before the first row is
  scored against new values and written after the last one, so a crash in between
  leaves no record and the next recovery scores that Topic again. Removing it
  first matters when the change is undone before the next start: the old record
  would match again although some rows were scored against the other values
  (`crates/xaga-core/src/embeddings/db/topic_scores.rs`).
- **Local resources before Entry Markdown:** body images are saved to
  `<library>/images/<id>/<hash>.<ext>` before Markdown referring to
  `../images/<id>/<hash>`. A fetched favicon replaces
  `<library>/metadata/favicons/<normalized-url-hash>` atomically before its reference is
  saved. Failed acquisition or replacement preserves the previous reference and
  bytes. A crash before Markdown can leave unused resources; per-entry image
  cleanup runs on the next save. Writable document index recovery collects
  shared favicon references during its Entry walk, including PDF companions
  shadowed by canonical Markdown. The library writer removes unreferenced
  shared files only after a complete scan with no overlapping article save.
  The writer excludes new article saves while it removes those files.
  Local reads do not fetch resources. A favicon that the library lacks, or that was
  last requested more than 30 days ago, is
  [requested after its article is saved](../security/handling_persisted_content.md#images-in-summaries-and-bodies).
  `save_favicon` then writes the file before the article's reference, in the Entry's
  lane. A crash before that write leaves an article without an icon, or with the old one,
  and the next load that uses the icon requests it. Read-only instances cannot replace
  favicons. Delete the
  Entry `.md` before its image directory (`save_article` and `persistence::images`).
- **Smart Folder definition and favorite:** a journal precedes the two writes, so
  an interrupted creation or removal is finished on the next writable startup or
  Smart Folder change. See [Smart Folder favorites](../library/favorites.md#smart-folder-favorites-024).
- **Tag retirement and Smart Folders:** deleting or merging a Tag removes or
  replaces its ID in every Smart Folder's criteria before the transition record
  is finished. The step is the last one before retirement and is safe to repeat:
  a crash before it leaves the record, so recovery runs it again, and a crash
  after it leaves folders that no longer reference the Tag. Folder edits and this
  step share the favorite writer lane. Saving a folder drops Tag IDs the registry does
  not offer, so a late save cannot restore a retired ID. See
  [Smart Folder criteria](../library/organization_model.md#smart-folder-criteria).
- **External changes:** startup recovery reconciles external edits and migrations
  from files. They are not synchronized live.

### Queued vector completion

Row creation, deletion, and metadata reconciliation precede vector completion for
Entries, Topics, Feeds, and Annotations. A queued embedding snapshot may have been
overtaken by a committed deletion, replacement, or edit. Vector completion skips
absent rows and rows whose checksum differs from its input, and changes only the
vector on a matching pending row. It must not recreate a deleted row or restore
older content or metadata. Entry reconciliation covers Annotation content as well as
IDs, so same-ID comment edits discovered by recovery have current rows before embedding.

If a batch of rows cannot be written during a build of the index, vector completion does
not create the missing rows. The next start resumes the build and adds them.

Recovery compares cached Annotation IDs against the Annotations actually present
in the source files. A surviving parent Article does not preserve an orphaned
Annotation row. Recovery still withholds deletes when the library cannot be fully read.

### Index rebuild

Only the user's **Rebuild Index** command deletes the index. Startup and a failed open
never do. The index holds nothing that the library files do not.

`rebuild` holds `indexing_transition`, so it cannot overlap an indexing change, a
library upgrade, a focus check, or shutdown. It refuses instead of waiting
(`src-tauri/src/commands/index_rebuild.rs`). The order matters:

1. **Load the model.** Without it no new index can be filled, so the existing index stays.
2. **Stop readers and the service.** The exclusive `indexing_reads` guard waits for reads
   that are running. The app drops its read handle, so that nothing keeps reading the
   deleted files.
3. **Finish Tag changes in the files.** An unfinished rename, merge, or deletion finds
   its Entry files through the index. With an empty index it would find none and retire
   the Tag, and the labels left in the files would become a new Tag.
   `conversion::patch_files` therefore applies each recorded change to every Entry
   file, including Trash. The records stay, and the build retires them. A failure stops
   the rebuild with the index in place.
4. **Delete the index.** `EmbeddingsDb::delete_index_directory` renames the directory to
   `embeddings.deleted` before removing its files. A crash leaves a whole index or none,
   never part of one. The next writable open removes files that remain.
5. **Start a new service and queue recovery.** Both happen under the
   `embedding_service` lock. A command saves its file before it takes that lock to queue
   its index change. Recovery therefore reads the change from the file, or the new
   service receives it.

The `rename_tag` command is refused until the rows are written, because it finds its files
through them.

A crash after step 4 leaves an empty or partial index. The next start resumes the build.

### Stages of a build

A first build, a rebuild, and a build that resumes all run in two stages. The embedding
service stays the only writer of the index
(`crates/xaga-core/src/embeddings/service/staged_build.rs`).

**Rows.** A scan reads the library in its own task and sends the missing rows in batches.
For a row that differs from its file, it sends the ID. The service writes one batch at a
time. Between batches it handles shutdown and the Interactive and Regular tiers. Other
recoveries and the Maintenance tier wait for the end of the stage.

- **Changes during the scan.** The service notes the ID in every message it handles. It
  does not add a noted record from a batch, because the scan may have read the file before
  the change. It makes the rows match the file as it is then, or removes them if the file
  is gone. An article and its annotations are treated together and are never split between
  batches.
- **Feeds.** The scan reads the Feeds before the articles, so each row is written with its
  Feeds. A Feed change that the service handles during the scan replaces what the scan read.
- **Tag changes.** A merge or deletion finds its files through the index, so both wait for
  the end of the stage. The scan recognizes the labels of an unfinished change, because
  its record reserves them. If rows could not be written, a merge is refused and an
  unfinished change waits for the next start.

**Vectors.** The service finds rows without a vector in the index, 256 at a time, and reads
their files again. If the file no longer matches its row, the service corrects the row
first. It computes one vector at a time, and only when no other tier has work. Topic
vectors run on the Interactive tier. A row whose file is missing or unreadable, or whose
vector fails, keeps its place and is passed over. The service goes through the rows again
only after a pass that finished at least one. Topic matching, compaction, and index
creation follow the last vector.

### Unfinished builds

A first build and a rebuild both fill an empty index. `.xaga/embeddings.building` records
which part is still missing, so that a partial index is not reported as complete after
Xaga quits (`BuildStage` in `crates/xaga-core/src/embeddings/rebuild.rs`):

1. The service writes `rows` before it adds the first row.
2. It writes `vectors` once every row is written.
3. It removes the file after the last vector. If some rows could not be written, the file
   stays at `rows` and the next start resumes the build.

At startup, `EmbeddingService::unfinished_build` looks for an empty index or this file. If
it finds either and the library has records, startup recovery reports its progress like a
rebuild. Otherwise recovery is routine and is not reported.

A resumed build runs both stages again. The first adds only the rows that are missing and
corrects those that differ from their files. The second computes only the vectors that are
missing. `Message::StartVectors` marks the point between them. A file that cannot be read
does not keep a build unfinished, because every later start would report it again.

The file is derived data. Without it, recovery still completes the index but does not
report the build.

### PDF representation replacement

The selected Entry's frontmatter `reference` points to the original binary.
For a PDF save, the writer validates the bytes, atomically commits the
reference in the selected Markdown record, then atomically commits the PDF.
An interrupted save can leave a reference to missing bytes. A failed
reference commit prevents the byte write. PDF replacement preserves existing
bytes until the atomic byte write succeeds.

After an HTML save or explicit PDF removal, the Entry lane deletes and syncs
the PDF before clearing its reference. An HTML save retains the selected
Markdown document, including when it resides under `pdfs/`. If interrupted
before deletion, the old PDF can still open until cleanup completes. If
interrupted after deletion, the existing reference resolves to no resource.
Download staging remains outside the library.

### Article Trash

The Entry lane records the direction and participating files in
`metadata/trash-journal/` before moving an article. Each file receives its new
name before the old name is removed. Both names can survive an interruption.
Recovery recognizes them as the same file and completes the move without
replacing an occupied destination. The move to Trash relocates the canonical Entry after any PDF companion.
Restore places the canonical Entry before the companion to preserve lookup
precedence during the move. The journal is removed only after the moves and
directory updates are durable.

Empty Trash first removes the articles' Reading History, before any deletion is
recorded: their visits, in one scan, then their saved Back/Forward destinations.
Losing history leaves nothing inconsistent. If this step fails, nothing else is
deleted, the articles stay in Trash, and the user can try again.

Empty Trash then records the confirmed articles and their relationship identities
before changing saved Feeds, Topics, or favorites. The existing writer lane for each
store applies those changes. Repeating the changes preserves deletion markers
and skips references already removed. The Entry lane then removes PDF bytes
and Markdown, followed by the article-local image directory. The journal
persists until these steps finish. Writable desktop startup finishes incomplete
deletions before normal browsing and index recovery. A shared favicon is
eligible for removal only after a complete reference scan that includes Trash.
If an article save or move overlaps the scan, Xaga retains the candidate.

After a move or restore commits, one index update reconciles the Trash flag
on the existing article and annotation rows, preserving their vectors. Recovery
compares the flag with the Markdown location and rebuilds missing rows from
active storage and Trash. Empty Trash removes the files before the index rows.
Recovery removes rows whose source is gone after a complete scan.

### Reading History

Reading History is an exception to the coverage above. Adding a visit does not wait
for the disk, and recovery does not check, repair, or reconcile visits against the
article files or the index. A crash can lose the latest visits or cut one short, and a
damaged line is skipped. This is intended; see [Reading
History](../library/library_layout.md#reading-history).

### Article reading state and explicit library upgrades

Reading-state writes run in the entry's library-writer lane and atomically patch
`is_unread` without changing tags, annotations, content, or unrelated timestamps.
Unread is stored as `is_unread: true`; marking read removes the field. Command
handlers enqueue typed `StatePatch` updates after the file mutation. LanceDB derives its
`is_unread` column from the saved read status. Index updates do not create tag markers.
Recovery compares the indexed boolean with the file independently of the content
checksum, so recovery corrects a crash between the file write and database update.

Core performs explicit conversion for app and CLI callers under the library write lock.
The shared converter owns all legacy-format rules. It converts entries sequentially
with sibling temporary files, file fsync, atomic rename and directory fsync,
without using the runtime `LibraryWriter`. Core owns the version manifest and its migration-state writes; the legacy
content conversion rules also belong to core. An existing boolean wins over a conflicting legacy `unread` tag;
otherwise the tag determines state.
The field update and removal of the legacy marker share one atomic replacement.
Read state is represented by omission, including normalization of explicit false.
Files already in the new representation require no rewrite. Conversion applies
the existing removal rule for unsupported `images` metadata.

A crash may leave a library partially converted. Rerunning the upgrade is safe:
it preserves converted files and retries index reconciliation even when no file
needs rewriting. Success requires both file conversion and index reconciliation;
errors identify unfinished work and cause a nonzero CLI exit status. The app
never performs this format conversion automatically.

Index reconciliation updates existing Entry rows in bounded batches of at most
1024 file identities, partitioned by the new boolean state. Each update changes
only `is_unread` and removes the legacy `unread` tag; vectors, memberships and
other columns survive. The bound limits LanceDB filter size and avoids a commit
per file. Missing rows are left for ordinary recovery. The converter retains at
most one article document and one batch of identities, rather than accumulating
the corpus in memory. Failed batches are retried from files on the next invocation.

After the file batches, a final index pass removes legacy unread markers from
stale rows as well, without changing their stored boolean state. Normal recovery
removes rows whose source is gone.

Mark All Read saves many Entry files before copying them to the database in
batches. A crash can leave some Entries unsaved, which stay unread, and saved
Entries whose rows are still unread, which recovery reconciles with the files.
Each batch updates existing rows in place, one commit per distinct value, so an
interrupted batch does not remove rows.

`UpsertBatch` deletes the changed rows and then adds their replacements. A
hard kill between those commits loses up to one batch of rows until recovery
recreates them from the files.

### Favorites membership

Favorite mutations serialize on one library-writer lane and atomically replace
`favorites.yaml`. A crash leaves either the previous complete membership or the next
complete membership; entity files are untouched. Committed changes are announced
to the UI without waiting for embedding work. The cache is derived from the store,
with favorite-state differences detected independently of content checksums during recovery.
Missing targets never cause removal of a reference.

The explicit shared conversion holds the library lock and scans legacy Entry, Topic,
and Feed files. For each marker it commits the typed central reference first,
then atomically replaces the entity file without the legacy marker. A crash in
between leaves redundant legacy state, never a lost favorite. Retrying merges with
already-transferred references, including unresolved references, and preserves
sequence order and unrelated entity data. It reconciles cached favorite state from the
central store even when no markers remain. Runtime parsers never restore favorites
from legacy markers. Conversion and cache errors make the CLI exit nonzero.

### Library version transitions

When the user chooses **Backup and Upgrade**, the app publishes the archive
under the library lock before calling the converter. Failed backup leaves the
manifest untouched. The core manifest API atomically records the pending target
before the shared converter changes a cache or converts source files.
The last completed version is retained while conversion is in progress. Only successful conversion and cache reconciliation
allows core to atomically replace the manifest with the completed target version.
A crash or reported failure leaves the pending marker. The same or a newer app
can retry, reapplying migrations from the original completed version. A newer
retry atomically advances the pending target before mutation; older apps cannot
lower it. Normal app startup opens supported version mismatches and incomplete upgrades
read-only. An unsupported or unknown version blocks opening. The app keeps ordinary writes disabled
through conversion and restart. Restart failure does not undo the completed
manifest, and reopening always rechecks compatibility and lock ownership. See [library version](../library/library_version.md).

### Article color markings

Article color assignment, recoloring, and removal serialize in the Entry writer
lane. One atomic frontmatter patch writes `color`, or removes it when unmarked,
without modifying annotations, organizational tags, reading state, or body. The
command carries the committed optional color in `StatePatch`: an absent patch
field leaves color unchanged; an explicitly absent value removes it. The index
update compares color values and emits `bookmark:changed` for assignment, removal, and
color-to-color changes. A first or cleared comment also emits it. Recovery
records again which articles have a comment when the index differs from the
files. Recovery compares file color with cached color independently of content
checksums and applies changes not yet copied to the database when a crash
occurred without recomputing unchanged content embeddings. Queued vector
completion preserves cached color, reading state, and favorite state rather than
restoring the older state snapshot carried by the embedding job.

The offline 0.13 converter commits color and legacy bookmark-marker removal in
the same atomic replacement under the library lock. A valid existing palette
color wins; a legacy marker without color supplies Blue. Retry re-reads converted
files and reconciles their cache state even if no file needs rewriting. It keeps
one document and at most 1024 identities/colors in memory, groups cache updates by
palette color, preserves vectors and membership columns, and only completes the
library version after schema conversion, reconciliation, and index creation.

### Tag definitions and transitions

Tag registry mutations serialize on the library writer's `tags` lane and
atomically replace `tags.yaml`. Article label changes remain in Entry lanes.
Recovery discovers definitions before indexing assignments and detects tag assignment differences independently of content checksums; unchanged vectors survive reconciliation.
Queued vector completion preserves the row's current tag IDs.

The 0.14 CLI upgrade persists definitions before each batch of cache assignments.
A crash can leave definitions ahead of the cache; retry resolves the same names
to the same IDs and reconciles the cache again. It never completes the library
version before definitions and assignments have been reconciled.

Pending rename/merge/delete records retain reserved identities, names, and
file/index checkpoints outside the cache. A pending batch precedes its writes;
its checkpoint follows successful writes. Revision checks refuse stale checkpoint
or finalization requests. Discovering more labels involved in an active operation invalidates the affected
completion checks or query cursors. The [tag storage contract](../library/tags.md#checkpoints-and-retirement)
specifies the records and the evidence required before retirement.

Tag deletion commits its reservation before submitting indexed cleanup. Each batch
persists both pending lists, removes file labels, then removes cached IDs before
advancing progress. A failure retains the batch for replay; routine recovery resumes it
before label discovery, and a build of the whole index resumes it once the rows are written,
including pending files.
Completion releases the name without a source verification pass. Missed source
labels can then create a new identity; an active deletion reservation prevents
that recreation. Queued snapshots discard retired IDs and remove labels belonging to an active deletion before dropping the affected rows
from its candidate set. See [runtime deletion](../library/tags.md#runtime-deletion).

### Annotation tag assignments (0.16)

Annotation assignment patches commit to the parent Markdown file before typed
indexing work and UI events are submitted. Unlike ordinary document upserts,
this narrowly owned lossless patch retains all other frontmatter bytes, including
unsupported fields; it does not interpret them. A crash in that gap leaves the source
assignment saved; recovery compares annotation tag IDs independently of content
checksums and reconciles the cache without re-embedding unchanged content. Delayed
vector jobs change only vectors on matching existing rows.

Rename/merge/delete pending file and index batches hold parent Entry IDs. Source
patches reread every current assignment in that parent and precede cache changes.
Recoloring changes the Annotation ID without changing the pending file address.
After cache loss, persisted parent batches replay before ordinary label discovery.
Old parent-ID checkpoints retain their encoding through the explicit 0.16 upgrade.
