# Library version metadata

Each library stores its own version in `<library>/metadata/library.yaml`. The version uses
the application's `major.minor` convention; patch, prerelease, and build suffixes
are excluded. Multiple libraries may have different stored versions at the same
time. There is no independent storage counter or global current-library version.

```yaml
format_version: "0.10"
```

`xaga-core` owns the path, typed model, parsing, serialization, atomic writes,
and migration-state transitions through the public `library` API. Callers supply the
application's major/minor at runtime. App startup obtains it from the application's
package information; the CLI supplies its own application major/minor. No build
script examines libraries or enforces a separate package-version assertion.

The manifest owns the last completed version. An explicit upgrade first writes a
pending target while retaining that version:

```yaml
format_version: "0.18"
migration:
  target_version: "0.19"
```

A library without a manifest is unversioned. Xaga refuses to open it.
Absence never implies a specific historical version. Opening an empty directory initializes a new library at
the running app version while holding the library lock. The directory counts as empty
when it holds only the lock file and the account files `settings.json`,
`easyprivacy.txt`, and `easyprivacy.json`. Startup can write those files before it opens
the default library, which shares their directory. Directories containing any other files
remain unversioned.

Core implements explicit content conversion and cache reconciliation through
`library::upgrade_library`. The app supplies the runtime target version and the function
that runs DOMPurify, and retains the exclusive library lock for the entire operation. The
CLI has no window to run DOMPurify in, so it refuses a library older than 0.37 before it
changes anything.
Core calls `begin_upgrade` before changing source files or cache state. Only
successful conversion and reconciliation permits `complete`, which atomically
writes the target as the completed version and removes the pending marker.
Interruption retains the pending state. A newer app can advance the pending
target and reapply the migrations from the original completed source version;
retries with an older app cannot lower a pending target.
Manifest writes use sibling temporary files, fsync and atomic rename.

The app exposes typed library status: read-only cause, completed version, pending
target and app version. Read-only startup waits for an explicit choice before
model initialization or download. The explanation dialog is mounted outside the
embedding readiness gate. **Continue Read-Only** releases startup; the lock
button in the sidebar reopens the dialog. Its tooltip says that the library is
read-only.

Supported older and resumable interrupted libraries offer **Upgrade** and
**Backup and Upgrade**. A newer library or future pending target offers
**Upgrade Xaga**, opening the fixed GitHub Releases page. Version 0.17 or
earlier, an unknown version, or an old layout blocks library access and offers
only **Quit**.

The app reserves the upgrade before starting a blocking worker, acquires the
exclusive lock, and rechecks metadata. **Backup and Upgrade** publishes the
archive under that lock before any conversion starts. Backup errors stop the
operation before the converter records a pending target. Progress is typed and polled;
observation failures retry without cancelling conversion. Duplicate submissions
and library switching cannot start competing operations. Ordinary writes remain
refused: conversion does not construct a runtime writer. No embedding model is
needed. Local source failures are collected while independent work continues;
failed prerequisites stop dependent work and leave the manifest pending.

After conversion, including failure, the app attempts to restore the read handle
independently of the embedding model. Restart failures retain that handle.
Recovery failure is explicit: derived reads reject instead of inventing empty
memberships and unknown counts are hidden.

On success the app saves the same selected library through the account settings
funnel, drains its writer if any, and spawns a successor. Spawn or settings failure
is reported separately from conversion success and permits restart retry. Normal
startup rechecks compatibility and lock ownership; completion never enables writes
in the old process. Opening a library still never upgrades it automatically.

## Feed article-view preference in 0.19

The 0.19 format adds the optional local Atom extension for
[Feed article view](../runtime/feed_refresh.md#feed-article-view). Existing Feed files
inherit the global default, so they require no extension during upgrade.
The explicit upgrade still advances the library manifest through the shared
upgrade workflow.

## Article comments in 0.20

The 0.20 format adds optional Entry frontmatter `note` for a whole-article comment
([`comment` since 0.35](#comments-in-035)), independent of bookmark color and passage annotation comments. Existing entries
without the field have no comment. Explicit upgrade advances the manifest through
the shared converter without rewriting existing entries solely to add a field.
See the [comment storage contract](organization_model.md#reading-state-bookmarks-and-color).

## Document indexing in 0.21

The manifest stores a library's document indexing preference. The optional
`document_indexing` field defaults to enabled, including for older manifests.
The library writer serializes preference changes and preserves the setting
through later format upgrades.

With indexing off, the desktop app skips ordinary index startup and reads
All Items from the shared Entry discovery path. Feed lists resolve membership
from Atom files and read the corresponding Entry files. The writer remains
available for ordinary file changes. Disabling waits for in-flight index
operations, drops queued jobs, and closes the command read handle and service. Enabling indexing starts the model and
normal recovery against the existing cache. Explicit format upgrades still
perform their required cache reconciliation.

## Smart Folders in 0.22

The 0.22 format adds the optional `metadata/smart-folders.json` store for
[Smart Folder criteria](organization_model.md#smart-folder-criteria). An absent
store represents an empty collection. Explicit upgrade advances the manifest
through the shared converter without creating a store or rewriting saved
records solely for Smart Folders.

## Article Trash in 0.23

The 0.23 format adds [Trash and its recovery journal](library_layout.md#trash)
and a Feed-local deletion marker. The explicit upgrade advances the manifest
through the shared converter. Existing articles remain in their current
locations.

## Smart Folder favorites in 0.24

The 0.24 format adds the `smart-folder` target to `pins.yaml` and the
[Smart Folder journal](favorites.md#smart-folder-favorites-024). The explicit upgrade
advances the manifest through the shared converter without rewriting saved
records. A Smart Folder definition saved by an earlier format has no favorite,
and the upgrade does not add one.

## Tag favorites in 0.25

The 0.25 format adds the `tag` target to `pins.yaml`; see
[Tag favorites](favorites.md#tag-favorites-025). The explicit upgrade advances the
manifest through the shared converter without rewriting saved records. Existing
tags have no favorite, and the upgrade does not add one. Older applications
cannot edit a 0.25 library; their version mismatch selects read-only mode.

## Reading History in 0.24

The optional `reading_history` field in `metadata/library.yaml` stores whether
reading history is enabled for the library. An absent field defaults to disabled.
The library writer serializes changes through the manifest lane, and explicit
library upgrades preserve the preference.

## Entry first-seen time in 0.25

The 0.25 format adds the `created` field to a saved Feed's entries, in the
`urn:xaga:atom` namespace. It holds the time Xaga first saw the Entry. An
Entry's `<updated>` means only the update time the publisher stated, and
`1970-01-01T00:00:00Z` means the publisher stated none. See
[Entry timestamps](../runtime/entry_timestamps.md#saved-representation). Explicit
upgrade advances the manifest through the shared converter without rewriting
saved Feeds or Entries. Entries saved before 0.25 have no `created` field and
keep the dates they were saved with.

## Manual Topic membership in 0.26

The explicit upgrade assigns tags to articles and annotations previously added
to Topics. The tag uses the Topic title or reuses an existing identity under
the tag registry’s comparison rules. Assignment writes preserve other
frontmatter and the document body. Legacy references remain readable for
upgrade retries, and Topic browsing uses semantic matches. Ordinary indexing
recovery projects the migrated assignments.

## Trash index state in 0.27

The derived LanceDB index adds `is_trashed` to retain article and annotation rows
until Empty Trash. Read-only queries can still use an older table without this
column. The explicit upgrade advances the manifest without rewriting article
files. Writable index startup adds the column and reconciles existing rows
against the Markdown locations.

## Runtime opening

At startup the app reads the selected library's manifest before creating its main
webview or starting a writer or embedding service:

- A completed version matching the app's major/minor may acquire the library
  write lock. Lock contention still produces a read-only instance, which may
  [acquire ownership on a later focus](../runtime/single_writer_library_lock.md#write-ownership-checks-on-focus).
- An empty directory is initialized at the app version and may open writable.
  On first launch, the app creates the default directory if it is missing.
  An explicitly configured library path must already exist at startup.
- A supported version mismatch or incomplete migration opens read-only.
- A version at or below 0.17, unknown version, or unsupported directory layout
  blocks opening. Startup preserves the original metadata.

Having a writer determines read-write mode; its absence means read-only. The
same command checks and disabled controls apply for every read-only cause. Such startup
performs no migration, source writes, cache initialization or recovery. Existing
cache reads remain available; an absent cache is not created by a read-only open.
Library switching checks the selected library before it closes the open one, and
keeps the open one when this version cannot open the other.

The `library info` CLI command reports the selected library's stored version and
pending target without taking a write lock, reading the corpus, or changing the
manifest. The CLI refuses ordinary library commands and upgrades for unsupported libraries.

Manifest reads are bounded to 64 KiB, use strict YAML without anchors, and reject
nonregular manifest files, unknown fields and malformed major/minor strings.
These parse errors preserve the original file. Explicit upgrade failures remain errors.

The advisory library lock excludes writers, not existing readers. Close library
users before an explicit upgrade. Already released binaries that do not read the
manifest cannot enforce its meaning.

## Directory layout compatibility

Xaga requires the layout introduced in 0.17 and a recorded version above 0.17.
A manifest found only at the root identifies an old layout. Simultaneous
manifests are an error. See [Library directory layout](library_layout.md).

## Feed timestamps

Version 0.18 adds local Atom timestamp metadata. The explicit upgrade advances
the library version and leaves existing Feed files readable. Feed writes preserve
the current file creation time in the local Atom extension before replacing the
file. Ordinary recovery fills missing indexed dates using the saved Feed and the
index-write time fallback. See [Feed refresh](../runtime/feed_refresh.md#feed-timestamps).

## Sanitized Feed data and escaped user text in 0.37

The explicit upgrade makes three changes, in this order. Each covers Entries, PDF
companions and Trash where it applies.

1. **What the user typed is escaped.** This covers Topic titles and summaries, annotation text
   and comments, article comments, Tag names, Smart Folder names, and the names of folders in
   Favorites. Before 0.37 they were saved as typed, so all of `&`, `<` and `>` is escaped,
   including in a reference that the user typed: `&lt;` becomes `&amp;lt;`.
2. **Saved Feed data goes through DOMPurify**, with the settings that a
   [refresh](../security/handling_remote_content.md#parsing) uses: article summaries, and
   the author names, summaries and content in Feed files. A file is written only when a value
   in it changes. Titles, identifiers, links and article text do not change. Each request to the
   window holds about 1 MiB, or one value when that is larger.
3. **The index rows get the new values and their
   [text](library_layout.md#data-ownership-and-derived-indexes)**, and keep their vectors. The
   next recovery embeds again the rows whose text changed, once.

Escaping twice would change a value again, and an escaped value looks like one that the user
typed. The upgrade therefore writes every converted file to
[`metadata/upgrade-0.37/`](library_layout.md#upgrade-staging-folder), adds a file named
`complete`, and only then replaces the originals. A retry starts again when `complete` is
missing. Otherwise it only replaces the files that are left. An edit made in another editor
between an interrupted upgrade and its retry is lost when the staged file replaces it. A
file that was deleted in between stays deleted.

When DOMPurify fails or times out, the file being converted stays as it was, and the upgrade
reports the error and stays pending. A file that Xaga cannot parse is logged and left as it is.

An imported bookmark's description was saved as text before 0.37. It cannot be told apart from
a summary that a Feed sent as HTML, so it goes through DOMPurify and is not escaped. A
description that contains something like `<b>` is shown without that part.

## Escaped titles in 0.36

Article titles, Feed names, and Feed descriptions are saved as HTML. Before 0.36, a title
from a website, an imported bookmark, or a Feed name the user typed could be saved without
escaping, so `Using the <canvas> element` would now lose its `<canvas>`. The explicit upgrade
escapes these values in Entries, PDF companions, Trash, and Feed files. It keeps each
reference that ends in `;`, whatever its name, and escapes the rest: `R&amp;D <beta>` becomes
`R&amp;D &lt;beta&gt;`. Running it again changes nothing. Aliases, comments, annotations,
Topics, and Tags do not change. A file that Xaga cannot parse is logged and left as it is.

The upgrade then writes the saved values and their
[text](library_layout.md#data-ownership-and-derived-indexes) into the rows the index already
has, and keeps the vectors. It covers unchanged files too, because an interrupted upgrade can
leave a corrected file with an old row, which recovery would not notice. A failure leaves the
manifest pending. A library without an index has no rows to correct.

Until it is upgraded, a library opens read-only, and a title can be shown without its `<...>`
part.

## Comments in 0.35

Explicit upgrade renames the frontmatter `note` of an article, and of each of its
annotations, to `comment`. It covers Entries, PDF companions, and Trash, and
replaces only the key, so the comment and the rest of the file keep their bytes. An
empty string loses its key. Annotations keep their embeddings, because the comment
text that their checksums cover does not change.

Only the upgrade reads `note`. An older library opened read-only shows no comments
until it is upgraded.

The upgrade leaves a file unchanged, lists it in the report, and continues when an
article or one of its annotations has a `comment` property beside `note`, or has one that
is not text. Another program could have written that property, and Xaga cannot tell which
one the user wants. A skipped file does not keep the upgrade pending. The app shows the
list and waits for the user before restarting, and the CLI prints it. A failed write
leaves the manifest pending, and rerunning the upgrade renames only what is left.

## Feed details in the index in 0.34

The derived LanceDB index adds each Feed row's `feed_details`; see
[Data ownership and derived indexes](library_layout.md#data-ownership-and-derived-indexes).
The explicit upgrade advances the manifest without rewriting Feed files. Writable index
startup adds the column without rewriting the table or its vectors, and recovery fills
it. Until then, and in a read-only library whose index lacks the column, the Feed list
parses every Feed file.

## Import dates in 0.34

Entry frontmatter gains an optional `imported` date for the
[Imported](organization_model.md#imported) list, and the index a nullable `imported_at`
column. The explicit upgrade advances the manifest without rewriting Entry files, because
nothing identifies articles imported earlier. Writable index startup adds the column
without rewriting the table or its vectors. A read-only library whose index lacks the
column lists nothing in Imported.

## Open Collection in saved history in 0.34

A saved Back/Forward destination in `metadata/reading-history/navigation/` records the
open Collection in `collectionId`, and `isFavorite` when it was opened from Favorites.
They replace `feedId`, `topicId`, `siteHostname`, `shortcutId`, `historyPeriod`, and
`articleScopeId`. `tagIds` now holds only several Tags browsed together. Xaga reads a
destination saved with the earlier fields as the same Collection, so the explicit upgrade
advances the manifest without rewriting saved history. Earlier versions reject a
destination that has the new fields; their version mismatch selects read-only mode.
See [Opening a Collection](../interface/list_view.md#opening-a-collection).

## Commented articles in the index in 0.34

The derived LanceDB index adds `has_comment` to each article's row, and an article with a
comment is [Saved](organization_model.md#saved). The explicit upgrade reads the article
files, including those in Trash, and records the ones with a comment. It does not change
the files or the vectors. An article file or an index that cannot be read does not stop
the upgrade: recovery compares the record with the files and corrects it. Writable
index startup adds the column when a table lacks it, and recovery fills it.

## Favorites file in 0.33

`metadata/favorites.yaml` replaces `metadata/pins.yaml`, and its top-level key is
`favorites` instead of `pins`. Entries, folders, and their order are unchanged; see
[Library favorites store](favorites.md). The explicit upgrade writes the complete new
file, then deletes the old one, so an interrupted upgrade can run again. A library
without `pins.yaml` gets no new file. An invalid `pins.yaml` is kept and leaves the
upgrade pending.

## Feed descriptions in 0.33

A saved Feed's `.atom` file gains the publisher's description as its Atom
`<subtitle>`, in plain text. See [Feed description](../runtime/feed_refresh.md#feed-description).
The explicit upgrade advances the manifest without rewriting Feed files. Each Feed
gains its description at its next successful refresh.

## One file for Reading History in 0.32

Visits move from one file per visit, in `metadata/reading-history/visits/`, to
`metadata/reading-history/visits.log`; see [Reading
History](library_layout.md#reading-history). The explicit upgrade writes the new file
with the time and view of every valid visit, then deletes the old folder. An
interrupted upgrade can run again. Saved Back/Forward destinations do not change.

## Article view in saved history in 0.31

A saved Back/Forward destination in `metadata/reading-history/navigation/` gains
the optional `articleView`, `"summary"` or `"reader"`. A destination without it
opens in the current default for its Feed, then the global default, so the
explicit upgrade advances the manifest without rewriting saved history. Earlier
versions reject a destination that has the field; their version mismatch selects
read-only mode.

A visit file in `metadata/reading-history/visits/`, the format until 0.32, gains the
same optional `articleView` as its JSON contents. Its name still holds its time. A visit without a
view stays an empty file, as every earlier visit is, so the upgrade does not rewrite
visits. Earlier versions ignore the contents.

## Smart Folder match choices in 0.30

Each Smart Folder's criteria gain `topicMatch` and `tagMatch`, `"all"` or `"any"`. A
folder without them reads as `"all"`, which is how earlier versions evaluate
every folder, so the upgrade does not rewrite the store for them. Any other value
makes the store invalid. See
[Smart Folder criteria](organization_model.md#smart-folder-criteria).

The derived LanceDB index adds each Entry row’s `feeds` list. Writable index
startup adds the column without rewriting the table, and recovery fills it from
the `.atom` files, so a library that an earlier 0.30 development build upgraded
gains it without another upgrade. Each Entry and annotation row’s existing
`topics` list now records the Topics the row matches, which recovery fills
from the row and Topic vectors and the Topic files; it needs no upgrade either. See
[Data ownership and derived indexes](library_layout.md#data-ownership-and-derived-indexes).

## Smart Folder criteria and Saved index state in 0.29

Smart Folders no longer have Document type or Date criteria. Explicit upgrade
removes `documentType` and `dateRange` from every folder in
`smart-folders.json` and rewrites the store only when a folder has one. A failed
write leaves the manifest pending, and rerunning the upgrade finds nothing left
to remove. Before the upgrade, a read-only library's store still reads, and
evaluation ignores those criteria.

The derived LanceDB index adds `is_saved`, derived from each row's kind, color,
tags and annotation IDs, with a bitmap index. Writable index startup adds the
column to an existing table and derives it for every row in the same commit.
Read-only queries on an older table without the column use the expression it
derives. Converting a library from before 0.14 rewrites color and tags in the
index, so that conversion derives `is_saved` again for every row. See
[Saved](organization_model.md#saved).

## Original resource references in 0.28

Explicit upgrade adds a frontmatter `reference` for each stored PDF with a
selected Entry, including in Trash. An Entry in `entries/` takes precedence
over a companion in `pdfs/`. A PDF without an Entry stays in place. A failed
write leaves the manifest pending, and rerunning the upgrade skips references
that already match.
