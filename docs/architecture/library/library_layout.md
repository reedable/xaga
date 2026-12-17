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
│   ├── pins.yaml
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
commits Feed suppression and removes saved Topic and pin references before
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
  optional article `color` and whole-article comment `note`, organizational tags, annotations and their direct readable-name tag assignments). Reading state is independent of organizational
  tags: `is_unread: true` means unread; an absent field or explicit false means
  read. Writers omit read state rather than persisting false. Collection unread
  counts aggregate member Entry booleans.
- **Topic `.md` files** store the Topic description and similarity threshold. Older files can retain manual references used by the 0.26 upgrade.
- **Pins** are owned by the library's ordered `pins.yaml` store of typed target
  references. Feed categories, Topic/article tags, and LanceDB rows do not own
  membership. Displayed pin state resolves central references against current
  targets; unavailable references remain stored until explicitly unpinned.
  See the [pin-store contract](pins.md).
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
  [Smart Folder shortcuts](pins.md#smart-folder-shortcuts-024).
- **`metadata/reading-history/`** owns recorded visits and saved Back/Forward
  destinations. Back it up with the visible library directories. Visit markers
  record UTC timestamps per Entry. Navigation records use saved identities and
  keep a durable cursor. The library writer serializes recording, preference
  changes, deletion, and clearing. An incomplete navigation write resumes from
  its pending record. Clearing retires the History directory by rename and
  removes it on the same operation or on the next writable open. Pending Trash
  deletion also removes the article’s visits and saved destinations before
  retiring its deletion record.
- **LanceDB** is the queryable index for the library. The library files are authoritative, and every index column must be reconstructible from them.

Topic results are derived from embedding similarity. The Entry row’s
`items` list continues to track its annotations for index recovery.

See [LanceDB write paths](../runtime/single_writer_library_lock.md#lancedb-write-paths) for
permitted producers and [Crash Consistency](../runtime/crash_consistency.md) for write
ordering and recovery.

## Conversion from the root layout

The explicit app/CLI converter records the pending target before relocating any
store or database. Each move refuses an existing destination and syncs both
parent directories; retries accept a completed move when its old path is absent.
Conflicting manifests are reported rather than choosing a version. The manifest
moves after the other stores. Favicon frontmatter references change from
`../favicons/<hash>` to `../metadata/favicons/<hash>` before completion; body image
references remain `../images/<id>/<hash>`.

Conversion retains both the legacy root lock and the internal lock. A live old
writer prevents conversion. After successful conversion the obsolete root lock
path is removed; the internal lock remains held through the operation. Older
executables are unsupported after conversion: old CLI commands that ignore
format compatibility cannot be prevented from creating a new root lock. Close
all library users before upgrading and use the matching app and CLI afterward.

App startup requires this conversion before browsing, offers upgrading, selecting
another library, or quitting, and keeps the gate closed after failure or
interruption. Completion restarts the app before normal operations. The gate is
specific to an unfinished layout conversion; future version differences in a
completed new-layout library retain existing read-only behavior.

The current CLI also refuses ordinary library commands until the layout is
converted. `library info`, `library upgrade`, and account configuration remain
available. This gate does not add a blanket version-compatibility restriction to
CLI operations on completed new-layout libraries.
