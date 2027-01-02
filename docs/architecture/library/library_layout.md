# Library directory layout

Core's `library` API owns paths and stored resource references. A library uses:

```text
Library/
├── .xaga/
│   ├── xaga.lock
│   └── embeddings.lance/
├── metadata/
│   ├── library.yaml
│   ├── favicons/
│   ├── feeds/
│   ├── favorites.yaml
│   ├── smart-folders.json
│   ├── smart-folder-journal.json
│   ├── tags.yaml
│   └── trash-journal/
├── entries/
├── topics/
├── pdfs/
├── images/
└── trash/
    ├── entries/
    └── pdfs/
```

Entry and Topic Markdown IDs and local Feed `xaga:id` values own record
identity. Filenames provide lookup indexes validated against the record.
See [persisted entity identity](persisted_entity_identity.md).

`.xaga/embeddings.deleted/` exists only while the index is being deleted. See
[index rebuild](../runtime/crash_consistency.md#index-rebuild). The file
`.xaga/embeddings.building` exists only while a build of the whole index is unfinished. See
[unfinished builds](../runtime/crash_consistency.md#unfinished-builds).

## Library location

A `LibraryLocation` holds the library's root directory and its internal directory, which
contains the lock, the index, the deleted index, and the record of an unfinished build.
`LibraryLocation::local` puts the internal directory at `.xaga/` in the root, and every
library uses it. Functions that open, lock, or index a library take the location and find
those files only through its internal directory. Functions that need only library files
take the root path.

## Entry location contract

The `library` API must provide the complete ordered collection of Entry scan
directories, including `entries/` and `pdfs/`. Entry discovery must use that
collection rather than assume that Entries occupy one directory. Only Markdown
Entry records are included; PDF bytes and other resources are not Entries to
parse as Markdown.

Entry lookup and selection of an existing write destination must share one
resolver using those locations. An existing `entries/{id}.md` takes precedence
over `pdfs/{id}.md`; otherwise the PDF companion is the Entry record. Discovery
must apply the same precedence and return each ID once. A lookup failure due to
unreadable storage must not be treated as absence or authorize a competing file.
Resolving a record does not move, merge, or delete it.

The selected Entry's optional frontmatter `reference` identifies its original
binary. Xaga resolves `../pdfs/<id>` only for that Entry's own URL hash, within
the live library or Trash as appropriate. It resolves only the binary path
`pdfs/<id>.pdf`, never the Markdown companion. A missing binary leaves the
Entry readable. The explicit 0.28 upgrade adds references for existing
binaries with a selected Entry, including in Trash.

All library paths, scan roots, and stored resource references must come from the
owning `library` API. Callers, including tests, must not hardcode library paths,
repeat the directory list, or implement their own location precedence. Keep
new-file destination construction distinct from resolution of an existing Entry
so creation does not bypass an existing PDF companion. See
[DRY](https://github.com/reedable/reedable/blob/main/docs/principles/dry.md).

Recovery, bookmark export, summary repair, and library conversions use the
same streaming traversal. Missing roots are empty. Errors leave the scan
incomplete, so recovery withholds deletions based on absent records.

Back up every visible directory, including `metadata/favicons/` for shared
website icons. See [Data ownership and derived indexes](#data-ownership-and-derived-indexes)
for the authoritative library records.

With all library users closed, `.xaga/` may be omitted from a backup or deleted.
Writable startup recreates its lock and missing database, and normal recovery
rebuilds derived data. Rebuilding vectors requires the embedding model and time;
read-only startup does not create a database. Do not delete an active lock file.

## Trash

An article is in Trash when its Markdown is under `trash/`. Trash uses the
same Entry lookup order as the main library, so a canonical Entry still takes
precedence over a PDF companion. The move carries the canonical Entry, the PDF
companion, and the PDF bytes when they exist. Article images and shared favicons
keep their original locations and references. Back up `trash/` and
`metadata/trash-journal/` with the other visible directories.

Each pending operation records the affected article before moving or deleting
files. A completed move or restore removes its journal record. Empty Trash
commits Feed suppression and removes saved Topic and favorite references before
removing the article files, then removes the article's image directory. Each
store update uses its existing writer lane. Writable startup resumes pending
work before indexing. LanceDB retains article and annotation rows while their
source is in Trash. The derived `is_trashed` flag excludes them from ordinary
queries. Empty Trash removes their rows. See [Crash Consistency](../runtime/crash_consistency.md).

## Data ownership and derived indexes

Xaga applies the shared [Single Source of Truth principle](https://github.com/reedable/reedable/blob/main/docs/principles/dry.md#single-source-of-truth)
through these storage contracts:

- **`.atom` files** own feed membership (the entry id-set per feed).
- **Entry `.md` files** own entry content and state (`is_unread` frontmatter,
  optional article `color`, whole-article `comment` and `imported` date, organizational tags, annotations and their direct readable-name tag assignments). Reading state is independent of organizational
  tags: `is_unread: true` means unread; an absent field or explicit false means
  read. Writers omit read state rather than persisting false. Collection unread
  counts aggregate member Entry booleans.
- **Topic `.md` files** store the Topic summary and similarity threshold. Older files can retain manual references used by the 0.26 upgrade.
- **Favorites** are owned by the library's ordered `favorites.yaml` store of typed target
  references. Feed categories, Topic/article tags, and LanceDB rows do not own
  membership. Displayed favorite state resolves central references against current
  targets; unavailable references remain stored until explicitly removed.
  See the [favorites store contract](favorites.md).
- **`library.yaml`** owns each library’s completed major/minor version and any
  pending migration target, as well as the library’s document indexing preference. Core owns the file API; an application version is a
  runtime input for comparison, never a replacement for reading the selected
  library’s metadata. See [library version](library_version.md).
- **`tags.yaml`** owns library tag identities, names, and pending rename/merge/delete
  state. Entry files own readable assignments; indexed tag IDs derive from both.
  See [Tag storage](tags.md).
- **`smart-folders.json`** owns Smart Folder identities, user names, and criteria.
  Members, unread counts and Saved counts are derived from the current library.
  `smart-folder-journal.json` holds an unfinished creation or removal; see
  [Smart Folder favorites](favorites.md#smart-folder-favorites-024).
- **`metadata/reading-history/`** owns recorded visits and saved Back/Forward
  destinations. Back it up with the visible library directories. `visits.log` holds
  the visits; see [Reading History](#reading-history). Navigation records use saved identities and
  keep a durable cursor. The library writer serializes recording, preference
  changes, deletion, and clearing. An incomplete navigation write resumes from
  its pending record. Clearing retires the History directory by rename and
  removes it on the same operation or on the next writable open. Emptying Trash
  removes the articles’ visits and saved destinations before anything else.
- **LanceDB** is the queryable index for the library. The library files are authoritative, and every index column must be reconstructible from them.

The Entry row’s `items` list continues to track its annotations for index
recovery.

Each Entry and annotation row’s `topics` list holds the IDs of the Topics it
matches: those whose vector has a cosine similarity with the row’s vector at
or above the Topic’s saved threshold. A row without a vector matches none.
The embedding service loads every Topic file’s threshold with the Topic’s
stored vector when it starts and when recovery starts, and scores each row as it
writes it
([`topic_scores.rs`](../../../crates/xaga-core/src/embeddings/db/topic_scores.rs)).
When a Topic’s vector or threshold changes, it scores every row against that
Topic and rewrites the rows that started or stopped matching; a deleted Topic is removed
from every row. Topic counts, Topic lists, and Smart Folders read the list, so they
agree on every row; a Topic list orders its rows by similarity.

`topic-records.json`, in the index directory, records a fingerprint of the vector and
threshold that every row was last scored against for each Topic. A Topic’s record is
removed before any row is scored against changed values and written after every row is.
Each recovery
scores rows only against the Topics whose record is missing: a Topic that changed
while Xaga was closed, one whose scoring was interrupted, and every Topic when a row
was written before the Topics loaded. It also removes deleted Topics from the rows
that still list them. An index from before these records has none, so its first
recovery scores every row against every Topic.

The Entry row’s `feeds` list holds the IDs of the Feeds whose `.atom` lists the
article. Rewriting a row from its Entry file keeps the list. Adding or
refreshing a Feed sends the article IDs its saved `.atom` lists, after the rows
of its new articles; deleting a Feed sends none. The embedding service then
adds the Feed to the rows that joined and removes it from the rows that left.
Each recovery reads every `.atom` and corrects the rows that differ, unless a
Feed file could not be read. A row whose list was never filled reads as null;
the [library filter](favorites.md#library-filter) then reads the Feed files. An
article whose row is first written after its Feed's last write, such as one
restored outside Xaga, gets its Feeds at that Feed's next refresh or the next
recovery.

Text from a Feed or a website, and [everything the user types](../security/handling_user_supplied_content.md#text-that-the-user-types),
is saved as HTML. The `title` and `summary` columns hold the saved form, which the app
sanitizes and displays. `title_text` and `summary_text` hold the same values as the user
sees them. Both are derived with `html_to_text` when a row is written. Text filters match
them, so `<canvas>` finds a title saved as `Using the &lt;canvas&gt; element`, and `<p>`
does not find a summary because of its markup. Embeddings use the same text. Where a table
lacks these columns, filters match the saved form.

Each Feed row holds the title, address, description, and dates from its `.atom`. Its
`feed_details` column adds the article view, the number of articles, whether the
publisher gave the update date, and the size and modification time of the `.atom` the
row was built from. The Feed list reads the directory of Feed files, and uses a row
only while its file still has that size and time. It parses every other file, so an
edit, a new Feed, or a change made outside Xaga shows before the index has it, and a
deleted Feed does not come back. A change that keeps both the size and the time is not
seen until the next recovery. Each write of a Feed file sends its new values to the
embedding service. Each recovery reads every `.atom` and corrects the rows that differ.

See [LanceDB write paths](../runtime/single_writer_library_lock.md#lancedb-write-paths) for
permitted producers and [Crash Consistency](../runtime/crash_consistency.md) for write
ordering and recovery.

## Backup and upgrade

The app creates the compressed archive in the folder that the user chooses, under the exclusive
library lock before conversion. It preserves the directory structure under one
root named for the library, its recorded version, and the local timestamp.
It excludes `.xaga/`, symbolic links, special files, and unreadable files.
A temporary file buffers one source file at a time so a read failure can be
skipped before its tar entry is written.

The writer creates a new `.tgz.wip` file, syncs the completed contents, renames
it without replacing an existing `.tgz`, and syncs the chosen folder.
On failure or interruption, any remaining work file stays in place. Backup
failure prevents conversion from starting.

## Upgrade staging folder

The [upgrade to 0.37](library_version.md#sanitized-feed-data-and-escaped-user-text-in-037)
writes converted files to `metadata/upgrade-0.37/` before it replaces any original. The
folder exists only while that upgrade is unfinished. Do not delete or edit it: a retry
finishes from it.

## Historical root layout

Version 0.17 introduced `metadata/` and `.xaga/`. Current Xaga requires both
the new layout and a recorded version above 0.17. An old layout or unknown
version blocks opening and upgrade. The CLI still offers `library info` for
inspection of the manifest.

The historical converter recorded the pending target before relocating stores
and the database. Each move refused an existing destination and synced both
parent directories. Retries accepted a completed move when its old path was
absent. The manifest moved after the other stores. Favicon frontmatter references
changed from `../favicons/<hash>` to `../metadata/favicons/<hash>`, while body
image references kept `../images/<id>/<hash>`.

That conversion held both the legacy root lock and `.xaga/xaga.lock` so a live
old-layout writer blocked conversion. After success the root lock path was
removed while the internal lock was still held.

## Reading History

`metadata/reading-history/visits.log` holds every visit, oldest first. The first line
identifies the file. Each record starts with a newline instead of ending with one, so
a partial record cannot run into the next:

```text
xaga-history
1798140604123456 a1b2c3d4e5f6 S
1798140671881204 a1b2c3d4e5f6 R
```

A record is a UNIX timestamp in microseconds, an Entry ID, and optionally `S`
(Summary) or `R` (Reader). A record without a view opens in the default view. An
article can have many records, including several on one day. A record is valid only if
it starts with exactly 16 digits and its ID is exactly 12 lowercase hexadecimal
characters. Any other line is skipped, so a record that was cut short or partly
blanked is never read as another article or another time.

[`visits.rs`](../../../crates/xaga-core/src/library/reading_history/visits.rs) owns
the file. It reads the whole file once and then only what was added, so a read-only
instance also sees new visits. Lists and counts are answered from that copy in
memory. Emptying Trash overwrites the articles' records with spaces in place, because
users empty Trash to free a full disk and a second copy might not fit.

**History is a convenience, and losing some of it is acceptable.** It is an exception
to the recovery that other library data gets, so that it stays cheap at runtime.
Nothing checks, repairs, or reconciles it against the article files or the index.
These results are intended and are not bugs:

- A crash can lose the latest visits, because adding one does not wait for the disk.
- A damaged record is dropped without a message.
- A damaged first line starts a new history when Xaga next changes the file. If the
  file cannot be read at all, Xaga reports the error and leaves it alone.
- A count under All can include an article whose file was deleted outside Xaga, which
  the list skips.
