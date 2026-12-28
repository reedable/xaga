# Tag storage

`<library>/metadata/tags.yaml` owns article and annotation tag identities and display names. Article
frontmatter owns readable-name assignments; LanceDB's existing `tags` string-list
column stores resolved UUIDs. Definitions are library-scoped. Feed, Topic, Site,
and Note tagging are not covered by this format. Annotation assignments are introduced in library format 0.16.

```yaml
tags:
  - id: 46fa4a27-1ddf-448a-a5e6-95691a29c602
    name: Research
```

Names are saved as HTML, here and in the assignments: `R&D` is saved as `R&amp;D`. The app
escapes and sanitizes a name [when the user types it](../security/handling_user_supplied_content.md#text-that-the-user-types).
Xaga compares names by their text, so an `R&D` typed in another editor is the same Tag.

IDs are canonical UUID v4 strings. Comparison trims surrounding whitespace and
uses Unicode lowercase conversion. There is no case folding, Unicode
normalization, transliteration, or locale-dependent comparison. `Research` and
`RESEARCH` match; `straße` and `strasse` do not. Creation or first-discovered
spelling is retained for display until explicit rename. Empty names are refused;
punctuation-only names are accepted. Duplicate IDs or comparison values are
invalid. Reads never initialize a missing store, which represents no definitions.

Registry reads and serialization are bounded to 12 MiB, matching the favorites store limit. This is a bound on definitions and active transition records, not on
the number of article assignments. Malformed YAML, anchors, unknown fields,
nonregular stores, and invalid records are refused before mutation. Serialization
does not preserve YAML comments or formatting.

## App creation API

The platform exposes `readTagStatus(signal)`, `createTag(name)`, and `onTagCreated`.
Native commands are `read_tag_status` and `create_tag`. The first returns a
[`TagSnapshot`](#runtime-rename), and the second returns one tag definition with `id`
and `name`. `read_tag_status` reads the current registry, including external edits, and
is allowed in read-only mode. Creation requires the library writer.

Creation atomically looks up or creates a definition in the registry writer lane.
A matching name returns the existing identity and display spelling without
rewriting the store. Active rename/merge aliases return the canonical assignment
identity and name; deleting names are refused. A new definition emits typed
`tag:created` with the committed definition after its atomic write succeeds.
Duplicates and failed writes emit no creation event. Discovery during indexing
uses the same identity lookup but does not emit this command's creation event.

Errors use `tags:invalid-name` for an empty trimmed name, `tags:deleting` for a
name reserved by deletion, and `tags:invalid-store` for registry read/write or
validation failures. Read-only creation uses `library:read-only`.

The Entry assignment picker consumes these APIs; creation alone does not assign
a tag to an Entry. These APIs use the existing 0.14 storage format.

## Entry assignment API

The Article Inspector's Tags view provides searchable toggle chips and creation
with immediate assignment. Assigned chips are filled and
expose `aria-pressed`; unassigned chips are outlined. Chip buttons support keyboard
activation. There is no Save action. Read-only inspection shows assignments while
disabling assignment and creation. A stored PDF uses the same picker and assignment
API with its resolved Entry. Annotation inspection shares this picker through its own assignment API.

Return and Command-Return in the tag field do different things, so that a
misspelled name never creates a tag:

- Return assigns a tag that exists. `tagChosenByName` picks the tag whose name
  matches the text exactly, or else the only tag that contains it. With several
  matches and no exact one, or with no match, Return does nothing and the text
  stays. The chip that Return would assign has an accent border.
- Command-Return creates a tag with the typed name and assigns it, even when the
  text matches part of another name. If a tag already has that exact name, it
  assigns that tag. The Create button does the same and shows the shortcut.
- Neither key removes an assignment. If the tag is already assigned, the text
  clears and nothing is saved.
- Assigning a tag, with a key or a click, clears the text and returns focus to
  the field. Removing one keeps the text. Text typed while a change is saving
  is kept.
- Names match as tag identity does (`tagNameComparison`). Return that ends text
  composition is ignored, and a tag that is being deleted cannot be chosen.

A chip has a context menu that edits the tag, which includes deleting it
everywhere. It is the menu of the tag's row in the Sidebar (`TagActions`) without
the favorite item, which belongs with arranging the Sidebar. One menu serves every chip. Read-only inspection has no menu.

Text below the tags says that a click changes only this article or annotation,
and that tags are renamed and deleted from the Sidebar. **Show Tags in Sidebar**
closes the Inspector and article drawers that cover the Sidebar, turns on the
Show Sidebar preference, opens the Tags section, and moves focus to it
(`showTagsInSidebar` in `ReadingPaneContext`). Both are absent when the picker is
read-only or the library has no tags.

`LITERAL_INPUT` turns off the system's completion, correction, capitalization,
and spell checking in every field that takes a tag name.

Chips are grouped after the search text filters the tags. A character is a
Unicode code point, and symbol grouping lowercases it as tag identity does
(`tagNameComparison`). Names are not normalized. Tags whose first character is
neither a letter nor a Unicode decimal digit form one group per symbol. All tags
whose first character is a decimal digit form one group, and all other tags form
one group. Groups appear in that order: symbols, digits, everything else.
`sortTagsByName` sorts the tags by name with `localeCompare` before grouping, and
symbol groups sort by their symbol with the same comparator. The library
filter's suggestions use the same groups.

Each group starts on its own row, below a plain text marker that shows what its
tags start with: the symbol itself, `0–9` for the digits group, or `A–Z` for the
last group, whatever its script. A marker carries no heading or group role.
There are no lines between groups. The space above a marker is larger than the
space below it, so a marker belongs with its own tags, and a group has no box,
border, or background. Chips have no check mark.
An assigned chip is filled and an unassigned chip is outlined. The assigned chip
also has a heavier border, which is the cue when forced colors replace the fill.
Each chip's border plus label padding totals the same in both states, so selecting
a tag does not move other chips. Article and Annotation tags are grouped alike.

`readEntryTags(signal, id)` reads assignments from the Entry file and resolves
them to registry IDs, independently of index readiness. `setEntryTag(id, tagId,
assigned)` adds or removes one identity. Native commands are `read_entry_tags`
and `set_entry_tag`. The writer rereads assignments inside the Entry lane,
resolves aliases, and patches only readable tag labels. Other assignments,
frontmatter, annotations, and body bytes survive. Adding uses the registry's
current assignment name; removing retains the definition. Unknown identities
and assignment to a deleting identity are refused before writing.

After a successful file write, the command carries `EntryTagChange` (`entryId`,
`tagId`, `assigned`) to an Interactive indexing job and the typed
`entry-tags:changed` event. Failed writes emit no assignment event. The index
applies that delta to the existing row without changing content, vectors,
reading/color state, or other assignments. If the row is missing, the service
indexes the saved Entry without computing a vector, so the next Tags query after
indexing can find it. The service remembers the latest saved assignment change for each affected
Entry/tag pair and applies it instead of older queued article values, including when such a
snapshot first creates the row. Starting recovery clears ordinary in-memory assignment changes before reading
the source again. Entries affected by a merge retain their markers so older
queued tag IDs still cause the source assignments to be reread. This bookkeeping is not persisted. Entry deletion also
discards its retained deltas.

Inspector instances subscribe before loading assignments and apply successfully saved changes that occurred while the initial read was pending. Navigation discards old target results;
closing the Inspector does not cancel an assignment already requested. External
article edits remain a recovery concern, following the existing reconciliation
contract. This API uses the existing 0.14 storage format.

## Tags in bookmark files

`export_articles` in `persistence/bookmarks.rs` writes every export. **Export Saved
Articles…** in the File menu passes `ExportedArticles::Saved`, which selects the Entries
that [`entry_is_saved`](organization_model.md#saved) accepts.
`exportTaggedArticles(tagId)` invokes native `export_tagged_articles`, which opens the
save dialog and passes `ExportedArticles::Tagged` with the ID, which selects the Entries
whose own assignments resolve to the Tag. Tags on annotations do not count.

Both read the Entry files, so they do not depend on the index, and they work in a
read-only library. They leave out Trash and write every tag of each Entry. Names come from the registry, so a file that still
carries an old name during a rename exports the current one. A Tag that is being deleted
is left out, and a name that is not registered yet is exported as it is.

An export does not wait for a rename or merge, and does not stop one. If one ends during
the export, an article that had the Tag at the start is still included. Names are the ones
that are current after all files have been read. An article with a name that was retired
during the export has its tags read again.

`TAGS` follows Firefox: names are joined by commas, and import splits on every comma.
A name that contains one arrives as several tags. Import trims each name, ignores
empty ones, and looks it up or creates it through `create_tag`, so the comparison
rules above apply. `Op::BookmarkEntry` carries the resolved IDs and saves the color and
tags in one write inside the Entry lane. If a tag cannot be saved, for example
because it is being deleted, the Entry is not changed and counts as failed. An
existing Entry only gains tags, and its file is not rewritten when nothing changed.

## Annotation assignment API (0.16)

Each annotation frontmatter record has an optional `tags` sequence of readable
names. Missing means untagged; removing the last assignment omits the field.
Assignments belong to that annotation, independently of its parent and siblings.
The registry and its alias, deletion, and comparison rules are shared with articles.

`readAnnotationTags(signal, entryId, annotationId)` and native
`read_annotation_tags` read the source file without requiring a cache.
`setAnnotationTag(entryId, annotationId, tagId, assigned)` and native
`set_annotation_tag` require the library writer and serialize in the parent Entry
lane. Missing, duplicate, unsafe, or malformed targets fail before mutation;
there is no fallback to article tags and no annotation creation. The assignment
write edits only that record's tags through lossless YAML spans, retaining other
frontmatter and exact body bytes. Comment saves and recoloring reread and preserve
saved tags; recoloring carries them to the replacement ID. Article refresh does
not own annotations.

Successful writes return and emit `AnnotationTagChange` (`entryId`,
`annotationId`, `tagId`, `assigned`) through `annotation-tags:changed` and enqueue
Interactive `SetAnnotationTag` work. Failed writes emit no assignment event.
The cache patch changes only tags on an existing matching annotation row and
parent reference. Missing or replaced targets are not recreated by assignment jobs.

Annotation snapshots carry readable labels and a separate list of registered tag IDs. Reconciliation compares assignments
independently of annotation checksums and preserves vectors on tag-only changes.
Vector completion owns only the vector on an existing matching pending row.
Recovery discovers annotation labels, compares their resolved IDs, and carries
those IDs through incremental and fresh-cache paths.

The service retains committed annotation assignment markers and parent IDs that
have received live annotation edits. Older queued article snapshots for these
parents reread current annotation state before reconciliation, preserving saved
assignments, replacement IDs, and comments. Recovery clears ordinary session
markers before taking new source snapshots. These markers are not persisted
assignment stores. Merge participants retain the existing source-reconciliation
protection after transition retirement.

The shared picker subscribes before reading, retains committed changes during
that read, and ignores other targets and superseded results. Writes already
requested continue when inspection closes. Article and Annotation tab selections,
reading position, responsive drawers, and focus behavior remain shared Inspector
contracts. Read-only inspection shows assignments and disables writes and creation.

## Tag query API

`listTagEntities(signal, tagIds, filter)`, `countTagUnread(signal, tagIds)` and
`countTags(signal)` call native `list_tag_entities`, `count_tag_unread` and
`count_tags`. All are read operations. `countTags` returns the unread and Saved
counts of every Tag for the [collection filter](favorites.md#collection-filter). It
makes one scan of the tagged rows, so its cost does not grow with the number of
Tags. An item that carries both participants of an active merge counts once for the
surviving Tag.
Query construction accepts canonical UUID v4 values, not interpolated tag names.

`TagSnapshot::select` in `crates/xaga-core/src/tags.rs` decides which Tags a
selection can use and which Tag IDs each one matches. Tag browsing, Tag unread
counts, the library filter, and Smart Folders all use it:

- A Tag that is being deleted or is not in the registry cannot be used. Tag browsing
  and the library filter then match nothing, and a Smart Folder reports the
  missing Tags. The caller's selected set is preserved.
- During an unfinished merge, either merging ID selects the survivor, which matches
  items that carry either ID. Selecting both is the same as selecting the survivor.

Resolving a selection reads the registry and never changes it.
`TagSnapshot::survivors` maps merging IDs to the survivor for Tag counts.

Queries restrict `kind` to Entry and Annotation and intersect assignments on each
individual row. Tags split between a parent and annotation never satisfy one result. During an
active merge, either participant in the cache satisfies the surviving selection;
each selected group ORs its participant IDs, and groups are ANDed. Ordinary
single-ID selections use `array_has_all(tags, [id])`. A Smart Folder that matches
at least one Tag uses one `array_has_any` of every selected ID and its merge
participants. The ID list is a literal list, which the LabelList index answers.
Unread restricts a nonempty selection to unread Entries. Saved includes
annotations and color-marked articles. Empty selection omits the tags predicate
and applies the same All/Saved/Unread membership as All Items. Unread counts
always restrict to unread Entries and never count annotations. Summary reads return mixed `ListEntity` records, omit vectors and article
content, and use the existing mixed-list ordering. The unread count uses a database
count of the same intersection, without materializing Entries or summing
individual tag counts.

Core index maintenance creates a LabelList index on `tags`, alongside the existing
kind/state bitmap indexes. Existing maintenance updates its indexed fragments.
This changes only a disposable derived index and uses the existing 0.14 format.
The app's shared navigation provider reads definitions from `tags.yaml`, refreshes
them on creation and index notifications, and discards stale count requests when
selection changes. External edits remain visible through the existing recovery
and registry refresh paths. Navigation/membership rules are documented in
[ListView behavior](../interface/list_view.md#tag-browsing).

## Mutation and indexing

Runtime registry mutations use one library-writer lane, `tags`, while holding the library write lock. Lookup/creation and discovery reread inside that lane, so concurrent
requests cannot create separate identities for the same comparison value. A
registry mutation atomically replaces the entire YAML file. The CLI's offline
conversion holds the exclusive library lock instead of using runtime lanes.

File-backed Entries carry readable labels and a separate list of registered tag
IDs. Index-backed Entries carry the stored IDs and unknown labels. An
unregistered label has no ID until recovery registers it. If the registry
cannot be read, the file remains readable and the tag IDs are unknown, so
indexing retains any existing assignments. An empty list clears assignments.
Reads use a name lookup map, and bulk reads reuse a resolver until the registry
file identity changes.

Recovery loads the registry before discovering article labels, registers unknown
names through the library writer, and compares resolved assignments independently
of content checksums. Tag-only differences are reconciled without changing existing vectors. Queued Entry vector
completion preserves current cached assignments. Reading/color/favorite updates do not
own tag assignments. Index-backed Entry summaries do not substitute indexed UUIDs
for readable labels; article inspection reads the source-file labels.

## Transition records

An optional root `transitions` sequence reserves identities and names while
bounded file/index work is incomplete. Rename, deletion, and merge have runtime
commands and resumable dispatchers.
The user-visible operation rules are in the [organization model](organization_model.md#tags).

A rename updates the definition's `name` and records its old name:

```yaml
transitions:
  - type: rename
    revision: 0
    id: 46fa4a27-1ddf-448a-a5e6-95691a29c602
    old_name: Research
    files:
      complete: false
```

Both names resolve to the unchanged ID. A case-only rename uses the same record.
A rename has no index-conversion checkpoint because assignments retain their IDs.

### Runtime rename

`renameTag(id, name)` invokes native `rename_tag`, requiring the library writer.
The serialized registry operation checks names and transition ownership, commits
the new name and alias, and starts bounded file work. It returns the committed
`TagSnapshot` (`tags`, `renaming`, `deleting`, `merging`). `readTagStatus(signal)` / `read_tag_status`
read that same shape without initializing a store. `tags:changed` carries typed
snapshots after rename acceptance and completion; checkpoints do not emit
unchanged definition snapshots. `tags:collision`, `tags:invalid-name`, and
`tags:busy` support inline dialog errors. Stale checkpoint revisions retry
internally; they cannot advance or retire newer progress.

Sidebar tag rows and the tag options of the hidden-Sidebar collection dropdown
share one context menu and prefilled edit dialog. A secondary click,
Control-click, or the Menu key or Shift+F10 on a tag row or option opens the
menu, whose items are **Edit Tag…**, **Export Articles…**, and the favorite action.
A sidebar row also offers [**Mark All as Read**](../interface/app_layout.md). The row has no
actions button, and its count stays visible. The favorite action reads **Add
to Favorites…** or **Move in Favorites…** by whether the favorite exists.
Feed, Topic, Site, and History rows use the same kind of menu. Closing the menu
returns focus to the row. Enter/form submission renames; Cancel/Escape
dismiss without mutation. Dismissal restores focus to the invoking control.
Read-only mode disables Edit; indexed file work shows Renaming…. An unfinished
transition blocks another rename on that identity. Inspector chips remain
assignment controls. Definition events refresh names in navigation and chips
without changing selected IDs or the current list.

Queued upserts carry the tag IDs on the Entry and its Annotations. Producers
queue the saved snapshots directly. During recovery, discovery rereads saved
assignments in the writer lane before registering names and refreshing the IDs
on those snapshots. The consumer applies rename, merge, and delete corrections
to the IDs it received, so queued snapshots cannot recreate retired names.

The dispatcher allows four active tag workers. Each queries the existing LanceDB
read table for parent Entry IDs whose article or annotations carry the tag UUID, ordered by
parent ID in batches of at most 1,024. It reads and rewrites only those candidate files. Index false positives
are harmless: each Entry lane rereads current labels and changes only the old
spelling. Missing/deleted Entries are skipped. Other labels, metadata,
annotations, and body bytes are preserved; rename does not rewrite indexed IDs.

Before file writes, the batch is persisted as `files.pending` with the prior
`files.after` cursor. After success, the cursor advances to the batch's last ID.
Restart replays pending IDs idempotently and resumes the indexed scan. Discovery
of old names invalidates the revision/cursor as before. No directory position is
used as an ordered cursor. If no cache exists, source cleanup remains recovery's
responsibility.

When indexed candidates are exhausted and all pending writes are committed, the
worker checkpoints completion and retires the old-name alias immediately. The
Renaming… status clears and another rename is available in the same session.
There is no subsequent verification or cleanup phase for rename.

The index is a candidate source, not an assignment authority. If it missed an
article, that file retains its old spelling. After retirement, ordinary recovery
or discovery handles that spelling as a newly encountered name under the usual
case-insensitive comparison rules. It can create a separate tag identity instead
of attaching the article to the renamed tag. Case-only spellings still resolve
to the existing identity. This is an accepted stale-index consequence; there is
no implicit merge or retained chain of old names. Merge confirmation provides explicit consolidation.

Recovery resumes unfinished indexed batches before discovering article labels.
It does not perform rename-specific full-file rewriting or alias verification.
Missing caches provide no indexed candidates beyond any persisted pending batch;
remaining old labels follow the same discovery rule. Repeated renames retain the
same tag UUID, and pending batches remain crash-safe until indexed work finishes.

Startup resumes indexed work while holding the existing library write lock. Shutdown
stops submissions, drains in-flight writes, waits for workers, and leaves
unfinished checkpoints durable. Background failures use the main window’s existing error-notification handler. Bounds and measurements are in
[index-first rename scaling](../runtime/design_scale.md#tag-rename-scaling).

### Runtime deletion

`deleteTag(id)` invokes native `delete_tag`, requiring the library writer. It
commits a deletion reservation and returns `TagSnapshot`; `deleting` lists the
reserved identities. Acceptance and retirement emit typed `tags:changed`
snapshots through the same notification path as rename. Checkpoints do not emit
unchanged snapshots. Rename and deletion refuse participants in any unfinished
transition. Unknown IDs are refused; read-only deletion uses `library:read-only`.

Delete is in the tag's edit dialog, reached from the tag context menu and from the Edit button when one tag is open. The menu
item shows progress in place of **Edit Tag…** while the tag is renamed, merged, or
deleted. One confirmation names
the tag and says its article and annotation assignments will be removed while articles and
annotations remain intact. Cancel/Escape performs no mutation. Read-only mode disables Edit, and with it
Delete; Deleting… identifies unfinished work and Edit is disabled for that tag.
Inspector chips disable assignments involving deleting tags; removing an ordinary
chip assignment still retains its definition.

After committing the reservation, the command enqueues typed `DeleteTag` work at
Interactive priority. Each service turn processes at most 1,024 indexed parent Entry IDs,
ordered by ID, plus persisted pending work. Both file and index pending batches
are durable before mutation. Up to eight Entry-lane file patches remove matching
labels without replacing other metadata or body bytes. Missing files are skipped;
index false positives do not remove unrelated labels. A single partial-column
cache update removes the UUID from that Entry batch, preserving other assignments,
vectors, content, state, and favorites. Only then do both checkpoints advance. Further
batches retain the arriving priority and yield between service turns. Shutdown
may leave work unfinished; the saved transition records the work to retry.

Discovery that checks the current source file and finds a deleting label records its Entry ID as pending file
work and invalidates progress, including when the cache missed that file. The
pending list retains the 1,024-ID bound; if full, discovery refuses the operation
with `tags:busy` rather than dropping cleanup work or overflowing the checkpoint.
Recovery can resolve the source after the batch drains. Ordinary reads and queue submission do not record pending cleanup, so a file absent from the index can retain a stale label. Older queued
article/assignment jobs also patch a currently deleting source label before
removing its cached ID, so they cannot hide a file from indexed cleanup. The registry resolver checks the current registry file’s identity and filters retired IDs from queued snapshots
and assignment deltas; it does not map them to a new identity with the same name.

Recovery completes unfinished deletion batches before discovering article labels,
using the same cleanup routine and cache writer. Pending files are replayed even
when the cache is empty or rebuilt. Failures preserve reservations and pending
work, surface through the existing error sink, and prevent recovery from proceeding
past unfinished cleanup.

Deletion finishes when indexed candidates and pending work are exhausted and both
checkpoints are complete. Before retirement it removes the Tag ID from the
criteria of every Smart Folder, and an interrupted deletion repeats that step. It
retires the definition and name reservation immediately;
there is no full-source scan, verification pass, or retained tombstone. A file
missed by the index may keep its label. After retirement, recovery or ordinary
discovery can create a new identity from that label, as with missed rename labels.
This accepted stale-index consequence differs from interrupted deletion, whose
active reservation prevents recreation and whose work resumes during recovery.

Deleting one of several selected tags removes its ID from the current navigation selection
without replacing the displayed list or reading pane selection. Deleting the only open Tag
[opens All Items](../interface/list_view.md#opening-a-collection) and keeps the reading pane
selection. Definition events are
retained even if acceptance and completion arrive before a UI render. The next
explicit navigation, filter change, or refresh queries the remaining selection. Bounds and
scale assumptions are in [deletion scaling](../runtime/design_scale.md#tag-deletion-scaling). An in-flight
query for the superseded selection cannot replace the retained list.

### Runtime merge

A rename collision offers a second, explicit confirmation naming both tags.
Cancel leaves both definitions and assignments unchanged. `mergeTags(sourceId,
destinationId)` invokes trusted native `merge_tags`, requiring the library write lock. Confirmation is disabled while either participant has an active transition;
the registry also rejects racing conflicts with `tags:busy`.

The command submits a typed merge request to the Interactive indexing queue. That
single consumer counts both indexed Entry populations and persists the survivor
choice before another cache job runs. It returns the committed snapshot and queues
bounded conversion at the same priority. A missing service refuses acceptance.
`merging` contains source/destination IDs, survivor ID, and destination name.
Snapshot `tags` exposes only the survivor under the destination name, while both
original definitions remain reserved in storage. Acceptance and retirement emit
`tags:changed`; checkpoints do not emit redundant snapshots.

Merge and deletion share `tags/conversion.rs`. Each step selects up to 1,024
parent Entry IDs, persists pending work, and runs up to eight atomic Entry-lane
patches. Each patch rereads article and annotation assignments in that file. Merge patches either participant label to the destination name and
collapses duplicate participant labels. It then changes only the cache's `tags`
column on rows carrying the losing ID. Rows already carrying the survivor remove
the loser; remaining rows replace it with the survivor in a second idempotent
update. Unrelated labels, body, metadata, vectors, read/color state, and favorites are
preserved. Independently persisted file/index pending lists are replayed without
dropping newly discovered file work, including after a cache reset.

The indexing session remembers participating IDs so delayed pre-merge Entry
snapshots or assignment deltas re-read that Entry's current source assignments.
This prevents an obsolete losing-ID assignment from overriding a later removal
of the survivor. This is session bookkeeping, not a persisted name alias or
tombstone. Recovery remembers active participants before resuming conversion and
then discovers source labels under the resulting registry.

Before retirement, the same conversion step replaces favorites on either tag with one
favorite on the survivor, in the [favorites store](favorites.md#tag-favorites-025). It then
replaces the losing ID with the survivor in the criteria of every Smart Folder,
once per folder. A resumed merge repeats both steps safely. Retirement then
removes the losing definition.

Sidebar/header status shows Merging… on the surviving tag. Selection IDs follow
committed merges, deduplicate, and retain the reading pane and current article list.
Subsequent explicit navigation or refresh includes assignments under either
participating tag ID for the current merged selection. Inspector assignments follow the survivor and refresh from source on
merge events and subsequent assignment events, avoiding late losing-ID deltas.
Bounds and measured batch costs are in [merge scaling](../runtime/design_scale.md#tag-merge-scaling).

### Merge and deletion records

A merge records `type: merge`, `source_id`, `destination_id`, `survivor_id`,
`destination_name`, `revision`, `files`, and `index`. Both definitions remain
until completion, reserving both names. Both names resolve to the surviving ID;
new assignments use the destination display name. The survivor is selected once
from indexed assignment populations: larger population wins; ties retain the
destination ID. Retries use that persisted selection. Finalization removes the
losing definition and sets the survivor's display name to `destination_name`.

Merge cleanup uses indexed Entry assignments for either participating ID and
persisted pending work. Recovery resumes unfinished batches before discovering
article labels, retaining both name reservations and the persisted survivor
choice. Completion retires the losing definition and transitional name mapping
without a full-source scan, verification pass, or retained tombstone. A missed
file may retain its non-destination label; after retirement, recovery or discovery
can create a new tag identity from it. This accepted stale-index consequence
differs from interruption, whose active reservations prevent recreation.

A deletion records `type: delete`, `id`, `revision`, `files`, and `index`.
Assignment by that identity is refused. File-label discovery recognizes the
reserved name without creating another definition; index reconstruction omits
that deleting assignment. Finalization removes the definition.

A tag can participate in only one transition. Unrelated definitions and
transitions can still change. Names reserved by a rename cannot be taken by
another definition. Merge/delete cannot begin on a participant of an active
rename, merge, or deletion.

The transition candidate queries include indexed article and annotation rows
in Trash. The file patch resolves the saved article in its current location.
Trash rows are excluded when the merge selects a surviving identity.

## Checkpoints and retirement

Each `files` or `index` checkpoint contains optional `after`, a bounded `pending`
Entry-ID list, and `complete`. `pending` contains at most 1,024 unique safe Entry
IDs. A complete checkpoint cannot retain pending work. `after` is the last
committed position in an ordered Entry-ID scan; it is not an operating-system
directory iterator position.

The producing dispatcher must persist its pending batch before mutation, execute
idempotent work, and advance the cursor only after the batch commits. A restart
retries the persisted batch. Checkpoint writes compare the transition's revision
and increment it, refusing stale workers. Newly observed old/non-destination or
deleting labels invalidate scan completion and cursors for the affected file/index
phases, preserve pending work, and increment the revision. This prevents a worker with an older snapshot
from retiring a name before newly discovered work is finished.

File read–modify–writes belong inside the existing Entry writer lane and use
validated atomic frontmatter patches. Registry replacement alone does not
serialize article changes. File work precedes its checkpoint; cache conversion
precedes its index checkpoint. Rename file completion covers its indexed candidate
batches. Merge and deletion file completion cover indexed candidates and persisted
pending work; merge candidates include either participating ID. Read or write failures in an
indexed rename batch retain the transition and pending work for retry.

Rename finalization requires file completion. Merge and deletion require both
file and index completion. The caller supplies completion evidence through those
checkpoints; storage rejects incomplete or stale finalization. Transition records
live outside LanceDB so a cache rebuild cannot discard their reservations or
progress. Retired names can subsequently create new identities.

## Library upgrade

The explicit 0.14 CLI upgrade initializes definitions from existing article labels
in discovery order and replaces existing Entry cache assignments with resolved
IDs in batches of at most 1,024 file identities. Each batch uses a partial-column
merge keyed by `id` and `kind`, with inserts and deletes disabled; different tag
sets do not create separate commits. Definitions are committed before the
corresponding cache batch. The converter retains one source document and a
batch of names/identities; it does not retain the article corpus.

Conversion preserves article files already using the 0.13 representation,
including organizational tags named `unread`, `bookmark`, or `pinned`. Legacy marker
conversion follows the source version: unread markers before 0.10, `pinned` markers
before 0.11, and bookmark markers before 0.13. Unversioned libraries use the
existing CLI legacy-conversion rules.

Failure retains the pending manifest version. Retrying reuses committed IDs and
reconciles cache batches even when files do not need rewriting. Only successful
conversion, reconciliation, and required index creation completes the version.

The converter reuses core cache maintenance at startup, every 100 batches, and
before completing the manifest. Core compacts fragments, deletes the versions from
before its [previous compaction](../runtime/index_access.md#freshness), ensures
scalar indexes, and brings existing indexes up to date. The converter then checks
its direct table handle out to the latest version so it cannot retain a version
that later maintenance deletes. Maintenance failure leaves the upgrade pending.

Measured scaling and extrapolation assumptions are recorded in
[Design scale](../runtime/design_scale.md#tag-migration-scaling).

## Parent-file lifecycle batches (0.16)

Rename, merge, and deletion query both Entry IDs and Annotation parent references.
Each half reads at most 1,024 indexed candidate rows; their parent IDs are sorted,
deduplicated, and capped at 1,024 files. The cursor is a parent Entry ID. A parent
with many matching annotations is patched once, including all current matching
assignments, rather than once per annotation. Cache conversion targets matching
article rows and annotation rows whose reference is in the pending parent batch.
It changes only tags. Merge survivor populations include both kinds of assignment.

Persisted `files.pending` and `index.pending` remain parent Entry IDs, so existing
unfinished transitions need no checkpoint encoding conversion. The 0.16 upgrade
validates the registry and preserves these records. Recoloring cannot strand a
pending file under an obsolete Annotation ID. Pending files replay after cache
loss. Index false positives are reread safely, while missed files retain the
existing documented stale-index consequences; no verification scan or permanent
tombstone is added. Bounds on candidate files do not establish a whole-process
memory or latency ceiling for arbitrarily large parent documents.
