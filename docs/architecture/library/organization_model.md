# Organization Model

This is the agreed target domain design. Refactors implementing it may still be
outstanding; the definitions below do not claim every current type or storage
path already conforms.

## User data

Xaga is a single-user system. [Site hostname handling](sites.md) defines the
normalization used for Site identity.

## Collections and identity

A Collection is something the user opens to browse the items in it. Each Feed, Topic,
Site, Tag, Smart Folder, History period, and folder in Favorites is one, and so are All
Items, Imported, and Trash. `Collection` is their shared type. Its members may be saved explicitly or
calculated from other data. Feeds, the sidebar section that lists every Feed, is not a
Collection. Neither are the Topics, Sites, Tags, and History sections, nor Favorites.

`ManagedCollection`
describes Feed and Topic: each has its own saved record, ID, and lifecycle,
independent of its current members. “Managed” does not mean every member is
selected manually.

All Items, Imported, Trash, and each History period work out their items from the
articles and have no saved record. A Smart Folder works out its items from saved
[criteria](#smart-folder-criteria) and is listed only in Favorites. A folder in Favorites
works out its items from the [favorites in it](favorites.md#folder-collections). All Items, Imported,
and Trash have nothing in common that sets them apart from other Collections, so no
type, list, or name groups them.

Collection IDs are unique across every kind. A route, saved reading history, and the
startup view record only the ID of the open Collection; see
[Opening a Collection](../interface/list_view.md#opening-a-collection).

Site is a Collection derived from article hostnames, without its own saved record or membership list. Its normalization rules are
specified in [Sites](sites.md). UI `Site.id` holds that normalized hostname,
explained by a code comment and the platform mapping, without a duplicate UI
hostname field. Backend hostname naming remains unchanged. Do not fabricate
creation timestamps or loaded member lists to make a Collection satisfy a common type.

In `src/domain.ts`, Entity exposes identity and title. ManagedEntity adds an
independent managed lifecycle, including creation time and optional descriptive
metadata. Countable supplies summary counts without requiring a managed record.
Collection combines Entity with an optional kind: Feed, Topic, Site, Tag, Smart Folder,
History, or folder. All Items, Imported, and Trash have none. Feed, Topic, Site, History,
and Folder add Countable; a Tag’s counts come from the tag counts.
`ManagedCollection<T>` combines Collection and ManagedEntity and adds
typed member references for Feed and Topic. Loaded references may differ from
authoritative counts. Guards require the appropriate kind and structural shape;
an article favorite carrying sorting counts does not become a Collection.

Every Collection opens the same way and retains the active filter. Managed editing
remains specific to Feed and Topic; Site Settings controls its favorite. Rust represents managed membership through
Feed/Topic fields and derived Site summaries through `SiteSummary`, without a
shared collection trait or any additional persisted representation. Its Entity
trait supplies identity and title; ManagedEntity extends Entity with lifecycle
accessors. Countable is independent of either trait.

Derived domain types and APIs use the Entity vocabulary: ListEntity,
EmbeddedEntity, EntityFilter, and EntitySort. List results use `Entry | PartialAnnotation` in TypeScript and a flat
`ListEntity` record in Rust. Code uses `selectEntity`, `listAllEntities`, and `list_all_entities` for
the corresponding operations.

The legacy Topic frontmatter `items:` key and the LanceDB Entry `items` column
both map to `entities` fields in Rust. Product labels
such as All Items and external component names such as Material UI's ListItem
retain their existing spelling.

Reference identifies a member entity without carrying that entity's descriptive
data or managed lifecycle. It identifies the member, rather than the collection
containing it; the collection's membership list establishes that relationship.

Rust uses one Reference definition for collection references and legacy Topic
records. An annotation reference can include the containing Article ID.
Markdown adapters preserve the stored `type` and annotation `reference` fields.
A Topic lists items whose cosine similarity to its embedding meets the
saved threshold. In code and technical explanations, similarity refers to
that cosine similarity score. The Topic sort **Most Relevant** orders
those matches from highest to lowest score.
The library upgrade converts former manual Topic associations into direct tags.

## Saved

Saved filters the current list. An article or stored PDF qualifies when it has a
tag, a bookmark, a comment, or at least one annotation. An annotation qualifies
as an independent result in any list that already includes it. Article and
annotation tag assignments remain independent.

The authoritative predicates live in `crates/xaga-core/src/saved.rs`. Markdown
supplies readable tag labels, and whether an article has a comment or
annotations. LanceDB supplies tag IDs, indexed annotation IDs, and
`has_comment`. An article's row records only that it has a comment, not the
text. An Atom-only preview has no local Saved metadata. Missing association data
is represented as unknown.

LanceDB derives an `is_saved` column from the same rule, and every Saved LanceDB
predicate is `is_saved = true`, which its bitmap index answers without reading
the `tags` or `items` lists. Each write that changes a row's color, tags or
`has_comment` derives `is_saved` in the same update. A database test checks the
Rust rule and `is_saved` against the same fixtures. A table created before 0.29
is opened only read-only until the upgrade, and there the Saved LanceDB
predicate is the expression that `is_saved` derived before it covered comments.
A table created before 0.34 has no `has_comment`, so until the upgrade a comment
alone does not make an article Saved. List payloads carry `isSaved` for each
article and annotation, which the ListView uses when it filters results locally.

Feeds, Topics and Sites carry a Saved count beside their entry count and unread
count. It is the number of articles and annotations in the collection that the
Saved rule accepts, each counted once, and equals the number the ListView shows
for that collection under the Saved filter. A Feed lists only articles, and its
Atom file stores no read or Saved state. The Feed list therefore takes both counts
from one scan of the index, where each article records the Feeds that list it. Until
recovery has recorded the Feeds of every article outside Trash, the list matches the
articles in each Atom file with the unread and Saved Entry IDs from LanceDB instead.
The counts returned after adding, refreshing or editing a Feed, and those printed by
`xaga feeds list`, always do. While a refresh is being indexed, the Feed list can
briefly differ from the Atom files. A Topic counts the Saved items among the entities
its ListView lists, and a Site counts the Saved Entries in the same index read
as its other counts. A favorite Smart Folder carries both counts from its
evaluation. `count_tags` returns both counts for every Tag.
`count_history_entries` returns the articles, unread articles, or Saved articles of each
History period. `count_folders` returns the three counts of every folder in Favorites. The [collection
filter](favorites.md#collection-filter) decides which count the sidebar shows.
Collection counts add no stored data and do not change the storage model. They
update through the events that refresh unread counts, and also after any change
to a bookmark, annotation, tag assignment or tag definition, or to Trash.

## Imported

Imported is a Collection of every article outside Trash that a bookmarks file
brought in or named, so the user can check that an import missed nothing. `import_bookmarks`
takes one timestamp for the whole file and writes it to each Entry's `imported`
frontmatter, in the same write as its color and tags. A later import replaces the date,
so an article is listed once, under its latest import. The date is separate from
`created`, which comes from the file's `ADD_DATE`. It does not make an article Saved.

The index mirrors the date in the nullable `imported_at` column. Recovery fills it from
the Entry files, and `query/imported.rs` reads the list from it, or from the files when
document indexing is off. Imported has no count and lists no annotations. Nothing
identifies articles imported before 0.34, so they are not listed.

**Clear All Imported…** removes the `imported` date of the articles that the current
filters list, and changes nothing else about them. `clear_imported` saves and indexes them
[in batches](../runtime/carry_intent_end_to_end.md), as **Mark All Read** does. An open
Imported list takes the rows out itself, because reading it again would
[keep them](../interface/list_view.md). An article that could not be saved stays.

## Favorites

Adding an article or collection to Favorites makes it available there. Library-scoped YAML
stores typed references centrally, rather than writing favorite state into the target’s files. References contain an entity type and stable ID; Site references store
the normalized hostname, mapped to UI Site identity. Tag references store the
stable tag ID. Titles and counts are resolved rather than copied into storage.
A Tag favorite opens Tags browsing for that tag.
See [Tag favorites](favorites.md#tag-favorites-025).

The root `favorites` sequence contains target nodes. Group nodes extend the tree with
`type: group`, a stable `id`, `title`, and `children`. The app opens a group as a folder,
which is a [Collection](favorites.md#folder-collections). It is a node of the tree and not a
favorite: it cannot be added to Favorites, and it does not change target content or
membership. The [favorites store contract](favorites.md#nested-groups-015)
defines group editing, ordering, counts, and expansion.

Retain unresolved references and display that the target cannot be found, with a
manual removal action. Restoring a target makes the reference usable again.
A Site with zero members is still a valid navigation target, with zero counts.
Removing a favorite preserves the open list and reading pane context.

## Smart Folder criteria

Each library stores named Smart Folders under `metadata/smart-folders.json`.
The library writer serializes edits and replaces the store atomically. Reads
are available without a writer. The store saves IDs, names, and criteria.
Evaluation returns members, unread counts and Saved counts without writing or caching them.

The Smart Folder dialog puts each label beside its control, with Name above a
Criteria section. It says that a result must match every criterion set and that
an empty criterion is skipped, and Name is required. An empty Topics or Tags
field shows "Any Topic" or "Any Tag". Topics and Tags use an
autocomplete input that shows each selection as a removable chip. Typing narrows
the suggestions, and chips already selected are not suggested.
Enter chooses a highlighted suggestion and does not save the folder. Below each
field, the sentence "Match … of these" holds a choice of "all" or "any". That
choice and Read status
(Any, Unread, Read) are radio groups drawn as joined buttons; the native radios
keep arrow-key selection and screen reader announcements. Colors are a row of
swatch buttons, each named for its color and pressed when chosen, with a ring
that shows the choice without relying on color. A saved Topic or Tag that no longer exists is a chip
labeled "Unavailable Topic (id)" or "Unavailable Tag (id)", the dialog keeps its
alert, and removing the chip removes the ID from the criteria without offering it
as a suggestion.

Each supplied criterion must match. The stored `topicMatch` and `tagMatch` are
`"all"` or `"any"`, and a folder saved without one reads as `"all"`. Any other
value makes the store invalid. With `"all"`, an entity must match every selected
Topic or have every selected Tag directly assigned; with `"any"`, match at least one
selected Topic or have at least one selected Tag directly assigned. Topic selection uses the
same matches as Topic browsing. Evaluation requires document indexing.
Topic and Tag criteria use stable
IDs and resolve their current names on evaluation. If a Topic becomes
unavailable, evaluation reports the affected criteria and preserves the saved
IDs. Retiring a Tag updates the folders instead, as described below. During a
committed Tag merge, both old labels resolve to the survivor. A folder saved with the
losing Tag stays available and shows the survivor's name, while only the
survivor can be chosen as a criterion. The reverse lookup finds folders with
a saved reference even after a definition disappears.

Saving a folder keeps the Tags that its IDs select when the writer processes the
save and drops the other IDs. During a merge, the losing ID is saved as the
survivor. A dialog opened before a Tag was deleted or merged therefore cannot
restore the retired ID. A Tag ID that has never been
in the registry, for example from an edit of `smart-folders.json`, is dropped
the same way on the next save.

Evaluation queries LanceDB and does not read the saved Entry files. Tags, read
status, colors, kind, Trash and Saved are LanceDB predicates. A Tag criterion matches the
Tag IDs in each row, resolved by the [selection rule](tags.md#tag-query-api) that
Tag browsing and the library filter also use. With Match all, each selected Tag is an
`array_has_any` of its merge participants and the Tags are ANDed; with Match at
least one, a single `array_has_any` takes every selected Tag and its
participants. A Topic criterion matches the Topic IDs each row records; see
[Topic matches in the index](library_layout.md#data-ownership-and-derived-indexes).
With Match all, a row must match every selected Topic; with Match at least
one, any of them. Annotations have their own color and tags and are always
Read. Unread counts include each matching unread Entry once, independently of
the reading-state filter. The Saved count is the number of matching Saved
Entries plus matching annotations, each counted once. Both counts are LanceDB
row counts and a count request returns no rows.

Library version 0.29 retired the Document type and Date criteria. The upgrade to
0.29 removes them from `smart-folders.json`. Before the upgrade, a folder that has
them still reads, evaluation ignores them, and a write leaves them out.

The trusted desktop commands list and edit folders, find folders that
reference a Topic or Tag, and evaluate a folder with or without its member list.
[Smart Folder favorites](favorites.md#smart-folder-favorites-024) describes creation
and removal.

Deleting a Topic or Tag, or merging Tags, names the Smart Folders that reference
the identity to be retired. Deleting or merging a Tag also updates those folders.
The confirmation says whether the Tag will be removed from their criteria or
replaced by the survivor, and names the folders left with no criteria, which then
list every article and annotation. Deleting a Topic does not update folders: they
keep the saved Topic ID and show it as unavailable. `delete_topic`, `delete_tag`, and `merge_tags` take
the folder IDs the user was shown, and `merge_tags` also takes the losing Tag ID
reported by `preview_tag_merge`. A change in either refuses the operation, and
the interface refreshes the warning for another confirmation. The merge check
runs on the indexing service immediately before it persists the survivor. A
folder edit that lands between a check and its write is not detected, but the
update below still covers it.

The update is the last step before the Tag's definition is retired, after the
favorite update of a merge. It runs in the favorite writer lane, where folder edits
also run. Deleting removes the Tag ID from each folder's `tagIds`. Merging
replaces the losing ID with the survivor in the losing ID's position and keeps
the survivor once when a folder referenced both. The transition record survives
until retirement, so a retry after an interruption repeats the step and finds
nothing left to change. See [Tag storage](tags.md#runtime-deletion).
Count requests skip list construction. The
[design-scale measurement](../runtime/design_scale.md#smart-folder-favorite-counts)
records the cost at two million rows.

## Reading state, bookmarks, and color

Unread is Entry reading state, separate from organizational Tags. Its lifecycle
and storage are described in [Article reading state](../runtime/crash_consistency.md#article-reading-state-and-explicit-library-upgrades).
Feed, Topic, and Site unread counts summarize member Entries rather than express
reading state on those collections. Their [Saved counts](#saved) summarize Saved
members in the same way.

Bookmarking an article or a stored PDF assigns a color from the annotation swatch palette.
Color is optional; removal of the color deletes the bookmark. There is no separate
stored or derived bookmark boolean. Article frontmatter stores optional `color`;
LanceDB carries the color, using an empty string for an unmarked Entry. An imported
bookmark without a supported color marks nothing, and an existing article keeps its
color. Palette identifiers
are `red`, `orange`, `yellow`, `green`, `blue`, and `violet`. Article marking
commands carry optional color through the writer and cache; `bookmark:changed`
announces assignment, removal, and recoloring even when membership stays marked.

For a stored PDF, the selected Entry owns the whole-document color. Xaga displays
the same palette for inline and external presentation and keeps the current
viewer open during a marking change. Legacy PDFs without an Entry are viewable
with the palette disabled.

The bookmark command publishes the committed color through the indexing service
before returning. If the Entry row is missing, the service builds it from the
saved Entry before responding, without computing a vector. If publication fails,
the UI displays the committed color and reports the Saved update failure.
Repeating the marking action retries publication.

In the ListView, articles show their bookmark color as a full-height
`0.25rem` left border with no top or bottom inset. Unmarked articles reserve the same horizontal space.
Screen readers receive “Bookmarked, [color]” alongside the title. Assignment,
recoloring, and removal update the indicator while preserving open-list membership
under the [ListView contract](../interface/list_view.md). Annotation presentation is unchanged.

[Exporting a Tag](tags.md#tags-in-bookmark-files) includes its articles whether
or not they have a color. **Export Saved Articles…** includes every article and stored
PDF that the [Saved rule](#saved) accepts, read from the Entry files, and leaves out
Trash. The file carries color and the article's own tags, but no comment or annotation,
so an article Saved only for one of those is not Saved where it is imported. Saved includes marked articles,
stored PDFs, and annotations. Article marking uses swatch interaction without
comment input; whole-article comments are stored independently in optional Entry
frontmatter `comment`. A missing field means no comment. Setting a nonempty comment
stores its exact text; clearing with null removes the field. An empty value in a file also means no comment.
Recoloring and deleting a bookmark preserve the comment, and a commented article
stays Saved; editing or clearing the comment preserves color, article body, and
passage annotations. Loaded `Article.comment` carries the comment. The trusted
`set_article_comment` command uses the serialized Entry writer lane and requires a
writable library. Whole-article comments are not copied into LanceDB or
embedded; the index records only that the article [has one](#saved). The
[bookmark pop-up](../interface/article_inspector.md#comments-and-colors) edits
the comment for the open article or stored PDF. Passage comments are stored as `comment` with
the Annotation and enter its embedding.

An article and an annotation are both `Commentable`: a managed record with an optional
`comment`. A `Document` is a `Commentable` with `content` of its own, such as an
article or a standalone `Note`. An annotation is not a `Document`, because its text
belongs to the article. A comment is never called a note.

## Tags

Tags are optional user-defined organizational labels, with zero or more per
article or annotation. Assignments are direct: tagging an article does not tag
its annotations, and tagging an annotation does not tag its parent or siblings.
Other entity kinds are not supported.

A library YAML registry has a root `tags` sequence of definitions containing
`id` and display `name`. IDs are UUID v4 strings, independent of names and stable
across renames. Article frontmatter contains readable names; the indexing
boundary maps them to IDs stored in LanceDB assignments. Definitions own identity
and naming; article files own assignments. The persisted format and checkpoint
contract are specified in [Tag storage](tags.md).

Compare names by trimming surrounding whitespace and applying Unicode lowercase
conversion to the comparison values. Do not use case folding or Unicode
normalization. `Research` and `RESEARCH` match; `straße` and `strasse` remain
distinct. Preserve the display spelling independently of comparison values.
Reject only names empty after trimming; punctuation-only
names such as `---` are valid. Creation spelling determines display casing.
Later casing variants reuse the definition; explicit case-only renames are
supported. Atomic lookup/creation enforces one ID per comparison value.

Writable recovery registers unknown labels before indexing their assignments.
First-discovered spelling supplies the initial display name; read-only access
must not write definitions. Existing definitions and active transitions take
precedence over discovery.

### Assignment and browsing

The Inspector's Article and Annotation Tags views presents searchable selectable chips. Clicking
a chip immediately assigns/removes that tag; removal preserves its definition.
An unmatched name offers Create “name”, which creates and assigns. No Save step
is required. The shared Inspector handles Articles and Annotations; its
presentation is specified in [Inspector](../interface/article_inspector.md). Annotation
assignment targets both the parent Entry ID and the Annotation ID.

A Tags sidebar list selects one tag at a time, as the other Collection lists do. Tags
browsing, which the selectable header also offers with several tags, lists
articles and annotations directly carrying every selected tag. No selection behaves as All Items under the existing
text and Unread/Saved/All filters. Saved includes annotations and color-marked
articles. Selecting an annotation opens its parent at the passage.
With tags selected, Unread lists only the unread articles that carry the selected
tags. Saved and All list the same items, because every tagged item is Saved. Presentation and sorting
are specified in [ListView behavior](../interface/list_view.md#tag-browsing).
Responsive access extends the existing selectable ListView header. The combined
unread count counts unread Entries in the intersection once, not the sum of tag
counts. State or assignment changes preserve the current list until explicit
navigation/filter changes refresh membership.

### Rename

Rename retains identity and rewrites the readable names of indexed Entry
assignments in bounded file batches, without changing indexed UUIDs. Both names
resolve to the same ID while that work runs. Once indexed batches are committed,
retire the old-name mapping and permit another rename immediately. Pending batches
and the ordered ID cursor survive crashes; restart resumes unfinished work before
recovery discovers names.

If the index missed an article, its file can retain the old spelling. Subsequent
recovery/discovery may recreate that name as a separate tag identity under the
normal comparison rules. This stale-index consequence is accepted. Rename does
not wait for a full-file verification scan or maintain old-name chains across
repeated renames. Consolidation requires explicit merge confirmation.

Sequence transitions of the same tag; unrelated renames may proceed concurrently.
Serialize each entire file read–modify–write in the Entry writer lane and replace
atomically. Atomic replacement alone does not prevent lost updates.

Rename is available through the tag context menu in the sidebar and the responsive
tag navigation, and through the Edit button when one tag is open. A prefilled dialog submits with Enter/Rename and cancels with
Escape/Cancel. A collision offers a separate explicit merge confirmation.
Show Renaming… and disable another rename for the affected tag during rewriting.

### Merge

A rename collision offers explicit merge confirmation; cancellation changes
nothing. The confirmation names both tags and the resulting single tag, and
prominently states that merging cannot be undone: the original article assignments
to the two tags cannot be restored. Use the destination name, but retain the ID
with more indexed Entry assignments; ties retain the destination ID. Persist that
choice for retries.
Only losing-ID assignments change in LanceDB. Files whose names differ from the
destination still require rewriting, regardless of which ID survives. Deduplicate
articles carrying both tags.

Favorites on either tag become one favorite on the surviving ID as the last step before
retirement; if both were favorites, the destination's favorite keeps its place. See
[Tag favorites](favorites.md#tag-favorites-025).

Reserve both names and resolve them to the surviving ID while bounded file and
index conversion runs. New assignments use the destination name. External
non-destination labels join pending rewriting. Wait for active transitions on
participants before merging, then block conflicting rename/delete/merge work on
them while allowing unrelated operations. Retire the losing definition and old
mapping after indexed conversion for either participating ID and persisted pending
work complete. Recovery resumes interrupted merge batches before discovering
labels, retaining both reservations and the survivor choice. Completion requires
no full-source scan or verification pass. A missed file may retain its
non-destination label and subsequently create a new identity during recovery or
discovery; this stale-index consequence is accepted, as with rename and deletion.

### Delete

Delete is available in the same menu and confirms removal of the tag
and its assignments without deleting articles or annotations. Assigned tags are deletable;
cleanup uses indexed article and annotation candidates grouped by parent Entry and persisted pending work in bounded,
checkpointed, resumable batches. Block new assignments and
rename/merge involving a deleting tag. External occurrences join pending cleanup
until completion. Recovery resumes interrupted deletion before discovering labels.
Completion retires the name reservation without a full-source verification pass.
A label in a file missed by the index can subsequently create a new identity
during recovery/discovery; no tombstone prevents this accepted consequence.

If the tag is a favorite, the confirmation says so. Deletion leaves its favorite as
an unavailable favorite until the user removes it.

Remove a deleted tag from active selection without clearing the current list.
The next explicit navigation/filter change refreshes membership. Removing an
assignment in Inspector chips never deletes the tag definition.

## Writing changes

Hold the library write lock and use writer serialization for saved changes.
After a write succeeds, pass its action and saved values to the index and UI as
typed data. Preserve read-only behavior
and make library-wide operations safe to interrupt and retry at the declared
[design scale](../runtime/design_scale.md). See the
[version lifecycle](../../development/release_cycle.md#version-lifecycle) for
releasing storage-format changes.
