# Library favorites store

`<library>/metadata/favorites.yaml` owns Favorites membership. Its path is derived by
`library::favorites_path`; the Rust `Favorites`, `FavoriteNode`, and `FavoriteTarget` types define the parsed format, and the platform exposes that model to the shared UI provider.

```yaml
favorites:
  - type: entry
    id: abc123
  - type: feed
    id: feed456
  - type: topic
    id: topic789
```

Target identity is type plus ID, independent of group placement. Sequence order is preserved; adding an existing
target is a no-op, and removing a favorite removes only that typed reference. Titles and
counts are resolved from current targets rather than duplicated in the file.
Missing stores mean empty membership. Malformed stores, duplicate targets,
anchors, unknown fields, and unsafe IDs are refused before mutation. Reads are
bounded to 12 MiB. IDs cannot contain path separators, parent traversal, or NUL.

Mutations serialize the parsed model; YAML formatting and comments are not retained.

Until 0.33 the store was `metadata/pins.yaml`, with a `pins` key. Xaga reads that file
when `favorites.yaml` is missing, so a read-only library that has not been upgraded still
shows its favorites. Writes only ever produce `favorites.yaml`. See
[Favorites file in 0.33](library_version.md#favorites-file-in-033).

All favorite writes use one Interactive library-writer lane, under the existing
library write lock. The complete file is replaced through a sibling temporary
file and atomic rename. A favorite edit does not modify the target entity. Library
read-only checks apply to every favorite command; target
navigation remains available in read-only libraries.

After saving a membership change, the command emits a typed `favorite:changed` event.
Organization commands emit `favorites:organized` with the committed `FavoriteEdit`. Both
notifications cause the UI to reread the current central tree. Request generations prevent earlier
responses from overwriting later snapshots; delayed notifications also read
current membership. Feed/Topic controls and the article toolbar show Favorites membership supplied by the
shared provider. Article favorites resolve source-file metadata without
waiting for cache recovery. The index mirrors membership in a disposable column, still named `is_pinned` so
that existing tables need no conversion;
recovery derives it from the central store, never legacy tags or categories.

Unresolved references remain in storage and appear in both sidebar and responsive
navigation as compact “Favorite Unavailable” rows. Opening a row shows its type
and identity in a details dialog, with **Retry** and **Remove from Favorites** actions. The
initial explanation says “We can’t find this topic/feed/article/tag,” describing
resolution failure without claiming a cause: bulk lists can omit unreadable targets. Retry reports user-safe read errors where available, refreshes
the corresponding shared list, and remains available in read-only libraries.
Removal is disabled in read-only libraries and affects only the favorite. Initial
Topic/Feed loading uses skeleton rows instead of unavailable-target errors.
Restoring a target resolves the same reference on the next target refresh.
Removing a favorite preserves the current list and reading scope.
Article favorites suppress counts and contribute zero to unread sorting.
**All Items** is library-wide navigation below the sidebar's filter panel, independent
of favorite expansion and collection filtering. The order that the
[collection filter](#collection-filter) gives favorites is presentation state and never
rewrites the sequence.

Site favorites use `type: site` and a normalized `hostname`, not an entity ID:

```yaml
favorites:
  - type: site
    hostname: example.com
```

The persistence boundary validates bare DNS hostnames and applies the Site
identity rules for case, international domains, and terminal dots. Favorite payloads
already carry Site identities: the article URL’s one-leading-`www.` alias rule
is not reapplied to them. For example, an article on `www.www.example.com`
derives to `www.example.com`, which remains unchanged across favorite reads/writes.
URLs, paths, ports, credentials, and IP literals are refused. Hostnames never
become filesystem path components. Equivalent Site references cannot occur twice.
Site favorite changes use the same writer lane and `favorite:changed` event as other favorites;
there is no Site entity row or cache favorite column to update.

Site Settings shows a read-only hostname and a **Favorite destination** dropdown.
The dropdown shows the current location from the shared favorites store, or
**No Favorite** for a Site that is not a favorite. Saving a different choice adds, moves, or
removes the favorite. In a read-only library, users can navigate favorite Sites and
inspect Settings. Favorites cannot be edited.
Favorite Sites use current derived total/unread counts and existing Site navigation.
Once the Site list has loaded, a favorite hostname absent from that computed list is
still a valid empty Site with zero counts, not an unavailable target. Its favorite
survives cache recovery and out-of-band changes. Initial Site loading uses the
same skeleton rows as other collection favorites. The collection filter's order
includes Sites; **All Items** is outside the sorted favorites.

Site targets extend the library format to **0.12**, implemented by **0.12.0-dev**.
Existing 0.11 libraries require the explicit
[CLI upgrade](../../library_upgrade.md). Flat Entry/Feed/Topic favorites
retain their representation and order. Older applications cannot edit 0.12
libraries; their version mismatch selects read-only mode. No Site membership is
persisted or converted, and Site references never create cache entity rows.

## Smart Folder favorites (0.24)

A Smart Folder target names a definition in `metadata/smart-folders.json`:

```yaml
favorites:
  - type: smart-folder
    id: 0b6f1c0e-8a1d-4d2c-9a57-0f6b1d0c2e11
```

The definition and its favorite are created and removed together. `set_favorite`
refuses Smart Folder targets, and `edit_smart_folder` performs both writes in the
favorite writer lane. It records the pending change in
`metadata/smart-folder-journal.json`, then:

- creation saves the definition before adding the favorite at the root;
- removal removes the favorite before removing the definition.

The journal is removed after both writes succeed. Writable startup and the next
Smart Folder change repeat an unfinished one; each step is safe to repeat. A
startup retry that fails is logged, and the journal stays.

**New Smart Folder…** in the menu of a group creates the Smart Folder at the root in this way,
then moves its favorite into the group with an ordinary move edit. The journal does not
record the group. If the move fails or is interrupted, the Smart Folder stays at the root.

Matching articles and
annotations are never modified. Smart Folder favorites move between folders like
other targets. Removing one removes the definition.

The Smart Folder dialog's Tags options list the available tags
in the order of `sortTagsByName`, the sort that orders the Inspector's tag chips
([Tags](tags.md)). Sorting changes only the displayed order, not the registry's
saved order or the folder's criteria. A saved tag that is unavailable is a
removable chip and is not offered as an option
([Smart Folder criteria](organization_model.md)).

Deleting or merging a Tag also rewrites the definitions that reference it, in the
same writer lane and before the Tag is retired. See
[Smart Folder criteria](organization_model.md#smart-folder-criteria).

The same evaluation derives an unread count and a Saved count. The favorite shows
the one that the [collection filter](#collection-filter) names. The frontend counts one folder at a time
and recounts, after a 400 ms debounce, on reading-state, bookmark, annotation,
tag, Trash, and index notifications. A folder whose saved Topic
or Tag no longer resolves shows an Error state with an unavailable count under All.
It is hidden under Unread and Saved, and adds nothing to the [folders](#folder-collections)
that hold it.

Each count is a LanceDB query, once per folder and per recount. The
[design-scale measurement](../runtime/design_scale.md#smart-folder-favorite-counts)
records the cost.

## Tag favorites (0.25)

A Tag target stores the stable tag ID, as Feed and Topic targets store theirs:

```yaml
favorites:
  - type: tag
    id: 46fa4a27-1ddf-448a-a5e6-95691a29c602
```

The same type and ID can appear once. A Tag ID and a Topic ID are different
targets, even if the strings match. The persistence boundary refuses unsafe IDs
and unknown fields, as for other targets. A Tag favorite changes through `set_favorite`,
the same writer lane and `favorite:changed` event as other favorites. No cache column
mirrors it, and tag assignments and definitions are unchanged.

The tag's context menu offers **Add to Favorites…**, or **Move in
Favorites…** when the tag already has a favorite. Either opens the
**Favorite destination** dropdown. It shows the current location from the shared
favorites store, or **No Favorite**, and saving a different choice adds, moves, or
removes the favorite. In every form that has the dropdown, **Remove from Favorites**
below it chooses **No Favorite** while the target has a favorite, and takes effect on
Save. A Smart Folder has no such button, because removing its favorite deletes its
definition. In a read-only library the menu item is disabled, and a favorite
tag can still be opened. The tag context menu is one component, so the sidebar
and the selectable header offer the same choice.

Opening the favorite selects only that tag. A Tag favorite carries the Tag's unread
and Saved counts, and sorts, filters, and appears in the native menu as other favorites
do. Initial loading shows the skeleton row until tag
definitions load. While a merge is active, a favorite on either merged tag resolves
to the surviving tag's name.

A favorite whose tag has no definition is unresolved and appears as “Favorite Unavailable.” Its
dialog names the target as a tag. Retry reads the tag definitions
again, and **Remove from Favorites** removes only the favorite.

**Deleting a tag.** The delete confirmation says when the tag is a favorite. Deletion
does not change `favorites.yaml`. The favorite stays unavailable until the user removes
it, as for a deleted Topic or Feed.

**Merging tags.** The merge replaces a favorite on either tag with a favorite on the tag
that survives, and the survivor takes the destination's name. When both tags are
favorites, the destination's favorite keeps its place and the other favorite is deleted.
This is the last step before the merge retires the losing definition, run by the
same conversion step that retires it, whether the merge finishes in the first
session or recovery resumes it. The update reads the current favorite tree under
the favorite writer lane and changes only these targets. Repeating it changes
nothing, so an interruption after the update and before retirement is safe. An
interruption before it leaves both favorites in place for the resumed merge to
replace. The UI rereads favorites when tag definitions change.

The Tag target extends the library format to **0.25**, implemented by
**0.25.0-dev**. Existing 0.24 libraries require the explicit
[CLI upgrade](../../library_upgrade.md), which validates the favorites store and
changes no saved favorite. Older applications cannot edit 0.25 libraries; their
version mismatch selects read-only mode.

## Collection filter

One choice of **Unread**, **Saved**, or **All** decides which collections the
sidebar shows, the count beside each, their order, and which items the ListView
lists. The choices are mutually exclusive. A panel above All Items holds
the three choices, All first, as a segmented radio group, and the
[**Filter library**](#library-filter) input. The choice and the filter apply
immediately. The panel is always shown and does not take focus at launch. Escape inside it
closes only the list of tag matches.

A section header has its chevron at the end, so that it differs from a folder, whose
chevron comes first. While the library filter is set, the number of Collections it
keeps takes the chevron's place until the header is hovered or focused. Unread and
Saved alone show no number. The library filter also makes the numbers of matches bold,
in the headers and the rows. The counts of All Items, the headers, and the rows end in
one column. Favorites counts the leaves of the favorite tree at every depth, not its
groups.

| Choice | Count shown                          | Collections shown            | Order                          |
| ------ | ------------------------------------ | ---------------------------- | ------------------------------ |
| Unread | Unread                               | With a positive unread count | Unread count, descending; name |
| Saved  | [Saved](organization_model.md#saved) | With a positive Saved count  | Saved count, descending; name  |
| All    | Articles                             | All                          | Name                           |

Under All, with indexing on and no library filter, **All Items** shows its
article count: every read and unread Entry in the library, without annotations or
items in Trash, whichever collection is selected. An empty library shows zero, and
the count stays empty until the index supplies it. It is the `entry_count` of
`get_all_entities_counts`, and moving an article to Trash or restoring it recounts it
with the Saved count. Every other collection shows its article count. A folder
counts [each article once](#folder-collections). A count of zero is not shown except beside All Items.

Name order ignores case and orders numbers naturally (Tag 2 before Tag 10).
Within the top level of Favorites and within each favorite group, favorites come
first and groups follow, each in the order above, so an expanded group never
pushes a sibling favorite out of view. A folder's count therefore does not place
it above a favorite. The native menu and responsive projections use the same
order. `favorites.yaml` order is unchanged. History periods keep their
chronological order in the History section.

The filter covers Feeds, Topics, Sites, Tags, History periods, Smart Folders, and
their favorites. A count equals the number of items that opening the collection
under that filter lists. A collection whose count has not been read yet stays
visible without a count. All Items, Imported, Trash, and article favorites always stay
visible. Article favorites show no count, but count in the folders that hold them. A folder
is hidden when no child remains. A group name
that matches the text admits its subtree, and the filter then removes favorites
without matches.

**Held order.** The counts update at once, but the sidebar sorts, hides, and adds
collections only when the user changes the filter: the Unread, Saved, or All choice, or
the words or Tags in **Filter library**. Whatever changes a count, such as reading,
**Mark All as Read**, or a Feed refresh, moves no row, and a collection that reaches zero
stays without a number. A hidden collection that gains matching items stays hidden.
Opening a collection or an article, collapsing a section, and hiding the sidebar change
nothing either. `heldOrder` in `CollectionFilterProvider` records the count and title
that placed each collection (`src/utils/heldOrder.ts`), and the filter and sort use those
in place of the live ones. Counts can be read a moment after a filter change, so the
order follows them for up to a second, or until something is read or saved. The
user's own changes show at once: a new collection appears where its count and name place
it, a renamed one keeps its place, and a deleted one leaves. The number of matches in a
section header stays live. The selector in the ListView header and the native Favorites
menu use the same order.

`CollectionFilterProvider` owns the choice for the session and starts at All.
[Restoring a startup view](../interface/list_view.md#restoring-a-view-at-startup)
sets the saved choice. Nothing else changes it: selecting a collection, creating a
Topic, and Back and Forward keep it. It is not an account preference, and the
retired `sidebar_sort` preference is ignored when settings load.

**View menu.** All, Unread, and Saved check items sit beside **Show Sidebar** in the
macOS View menu. Selecting one emits `menu:collection-filter`, and the provider
applies it. After every change the provider sends the choice to
`set_collection_filter_menu`, which sets the checkmarks. The items work while the
sidebar is hidden, where the filter panel is unavailable.

**Count sources.** Feeds, Topics, and Sites carry both counts in their list
payloads. `count_tags` counts every Tag in one scan of the tagged rows, and
`count_history_entries` counts every listed or favorite History period from the visits
in memory. `count_folders` counts every folder in one scan. The sidebar requests the Tag
counts under every choice while the index is available, and the History and folder counts
likewise. It requests them again, debounced, after changes to reading
state, bookmarks, annotations, tags, Trash, and the index, and History counts also
after a visit or Clear History. Folder counts also follow changes to favorites. See the [design-scale
measurements](../runtime/design_scale.md#sidebar-filter-counts).

**History counts.** All counts visited articles without reading the index or the
article files, so it includes articles in Trash, as the list does, and can include an
article [deleted outside Xaga](library_layout.md#reading-history). Saved compares the
visits with the Saved IDs from one query. Unread reads the ID of every unread article
from the index in batches, keeps only the visited ones, and compares the visits with
those (`crates/xaga-core/src/query/history.rs`). Opening an article marks it read, so
these are the articles that the user marked unread again. Few periods have any, so
Unread keeps every History Collection and History favorite visible, and one without
unread articles shows no number.

**Indexing off.** There are no counts. Collections are listed by name, none is
hidden by the filter, and the choice still filters the ListView. The same applies to
the sidebar while the index is initializing. The filter is available in read-only
libraries because it changes no library data.

### Library filter

**Filter library**, in the same panel, takes Tags and words. Typing offers the
Tags whose names contain the last words of the text (`textBeforeTag` in
`src/utils/tags.ts`). A Tag takes as many of those words as its name contains, and
choosing it leaves the words before them as text. Return with no Tag highlighted
keeps the text. The button beside the field lists every Tag not chosen yet. Both
lists use the Inspector's first-character groups, with headings that stay at the
top while their Tags scroll. Chosen Tags appear below the field, where a click
removes one and **Clear Tags** removes all.

An item passes when
it carries every Tag and its title, URL, or summary contains the words, ignoring
case; an annotation matches by its title. It combines with Unread, Saved, or All.
`CollectionFilterProvider` owns it for the session, and the [startup
view](../interface/list_view.md#restoring-a-view-at-startup) restores it.

While it is set and the index is available, it replaces the Unread and Saved
numbers: each Collection shows how many matching items it lists, Collections with
none are hidden, and the rest order by that number and then name. The native menu
follows. All Items, Imported, Trash, and article favorites stay visible, and article
favorite and Trash lists are not filtered.

A Collection whose name contains the text, ignoring case, is also kept, and the
six sections highlight every occurrence of the text in names, including group
names. The name match ignores Tags and the Unread, Saved, or All choice, so a
Collection kept only for its name can show 0 and open an empty list. A favorite
group whose name matches keeps every favorite inside it, and a match in a favorite's
identity keeps an unavailable favorite. With no text, nothing matches a name.
While Index documents is off or the index is initializing, no Collection is
hidden and no name is highlighted.

`match_library`
(`crates/xaga-core/src/query/library_filter.rs`) turns the Tags and words into a
context query. It returns the IDs of the items that match it, with the number
for each Feed, Site, Topic, Tag, Smart Folder, History period, and folder. Each Smart
Folder query extends the context query, so it compares only items in the
context. Each matching row records the Feeds that list it and the Topics it
matches, so Feeds, Sites, Topics, and Tags are counted from the matching rows
without another query.
Until recovery has recorded the Feeds of every matching article, the Feed files
are read instead; see [Feed membership in the
index](library_layout.md#data-ownership-and-derived-indexes). The ListView keeps the rows with the returned IDs, so a number and
its list agree. History Collections are matched by `list_history_entries`, which
checks words in Rust. The cost grows with the matching items; see [library
filter measurements](../runtime/design_scale.md#library-filter).

An open list keeps the items it has accepted, so removing a Tag from an article
does not remove it from the list, while the numbers follow the change. Items
that start to match join it. Another list, another filter, or Refresh lists the
matches afresh.

Only one match runs at a time. Changes that arrive during it share the next
one, because a started match cannot be cancelled.

The log records how long each step of a match takes, and how long each Smart
Folder evaluation takes. The Feed step also says whether it counted from the
index or read the Feed files. Users send these logs, so the lines hold only durations
and counts, never filter words, names, or IDs.

While Index documents is off or the index is initializing, there are no numbers,
Tags are unavailable, and words filter the listed rows.

## Sidebar height

Let `A` be the sidebar height available below Trash and `H` the combined
rendered height of the section headers. When `A < 2 * H`, a **Collection list**
dropdown replaces the expandable headers. At equality and above, the expandable
sections remain. Header measurements retain their normal layout width and font
metrics in compact mode, so changing layouts does not change the threshold.
Resizing and text scaling re-evaluate it.

The selector offers Favorites, Topics, Feeds, Sites, Tags, and, when it is recorded,
History. With indexing off, it omits all but Feeds and History. Its selected list
fills the remaining space and scrolls independently. Compact mode omits section
counts. Read-only libraries disable the toolbar's add button while retaining browsing. The
toolbar add button, filter panel, and All Items remain available. Nonselected content and measurement headers are inert
and excluded from accessibility navigation.

The selector uses the shared expanded-list view state. When all sections are
collapsed, compact mode displays Favorites without overwriting that state;
returning to the taller layout restores the collapsed sections. Choosing a list
updates the shared selection. Changing layouts or list sections preserves the
current article and browsing scope. Keyboard focus moves between the selector
and the section header when the focused control is replaced by resizing.

## Sidebar list rendering

`ExpandableList` uses React Virtuoso for the flat Topics, Feeds, Sites, and Tags
sections. The existing expanded content element owns scrolling in both tall and
compact layouts; Virtuoso measures variable-height rows and renders the viewport
plus a small overscan. React keys preserve row identity when collections reorder.
`useRowRearrangement` glides the mounted rows to their new places when their order
changes, which a count alone does not do ([held order](#collection-filter)). It only draws them with an offset, so Virtuoso keeps the geometry, and scrolling
moves nothing.
Empty results omit the virtualizer. Mounted rows expose their position and total
list size to assistive technology, and Tab/Shift+Tab scroll and focus adjacent rows
as needed so keyboard traversal can reach items outside the rendered viewport.
Multiple controls within a row keep their normal Tab order.

Favorites opts out with `virtualized={false}`. Its nested tree retains its group
collapse state, sticky ancestor headings, and drag-and-drop containers. Virtualizing
that tree requires a separate design for those behaviors; wrapping it as one
Virtuoso item would not virtualize its descendants.

## Nested groups (0.15)

Library format **0.15**, implemented by **0.15.0-dev**, adds group nodes:

```yaml
favorites:
  - type: group
    id: group123
    title: Research
    children:
      - type: site
        hostname: example.com
      - type: group
        id: group456
        title: Background
        children: []
```

Group IDs are unique across the tree and survive renames and moves. Titles are saved as
HTML, [escaped when the user types them](../security/handling_user_supplied_content.md#text-that-the-user-types).
They are trimmed and must be nonempty. A group's full path is the sequence of trimmed
titles from the root through that group. Compare each title exactly, including
any slash within a title. Typed targets remain unique across the entire tree. Strict YAML parsing bounds structural depth to 64;
the typed model also refuses more than 24 nested groups, including edits received
through IPC. The existing 12 MiB bound and unknown-field/anchor rejection remain.

`FavoriteEdit` operations create, rename, remove, or move nodes through the same
Interactive favorite writer lane. A move removes and appends the node in one atomic
store replacement; destinations inside the moved subtree are refused. New favorites
append at root by default. An explicit placement can append directly to any
existing group. New groups and moved nodes append in their destination.
Deleting a group replaces it with its children at the same stored position,
preserving child order and all target favorites. **Remove from Favorites** in the toolbar finds its target at
any depth.

Article Share adds a favorite only if the target is absent. Feed, Topic, and
Site forms submit a favorite edit when the destination selection changes.
The favorite writer applies the requested placement against the current tree and
keeps the stored position when the target already occupies that destination.
It resolves group IDs under the library write lock and rejects a missing
destination before replacing the store. Successful writes use the existing
typed favorite notifications. A failed projection refresh after commit is reported
separately from a write failure.

The destination dropdown reads the full shared favorite tree, including collapsed
and filtered-out groups. It and the **Move to…** dialog list groups in name order
within each parent, with subgroups under their parent, whatever the collection
filter. Labels show path segments and disambiguate identical paths with stable
group IDs.

The favorite writer checks path conflicts against the current tree before replacing
the file. Creating, renaming, or moving a group requires a unique path for the
edited group. A descendant path change or promotion may preserve an existing
collision between the same group IDs, but may not introduce one. Existing
duplicates remain readable, and unrelated changes can still be saved. Rejected
edits leave the stored tree untouched and report the conflicting path.
Browser capture mirrors this check in `src/platform/capture/MockPlatform.ts`
so it can exercise conflict handling without the native writer.
Recovery, entity projections, and article resolution flatten target references
from this same tree; groups have no entity or cache rows.

The interface calls a group a folder. The Sidebar toolbar's add menu
(`SidebarAddControl`) offers **New Folder…**, which opens a title dialog at root, and
**New Smart Folder…**, beside **New Feed…** and **New Topic…**. With Index documents
off it offers only **New Feed…**. The context menus of the Favorites, Topics, and
Feeds headers offer the actions of their own section. The Sites, Tags, and History
headers have no menu.
Each group has a context menu with **New Folder…**, **New Smart Folder…**, **Rename Folder…**,
**Mark All as Read**, **Move to…**, and **Delete Folder…**, which asks first. A secondary click, Control-click, or the
Menu key or Shift+F10 on the focused row opens it at the pointer or the row, and
closing it returns focus to the row. The row has no actions button, and its
unread count stays visible. Move to… offers the root and eligible groups
as a keyboard alternative to drag and drop. Dropping a row on a group, or
anywhere among its contents, moves it into that group. Dropping it on the Favorites header
moves it to the top level, which can hold only groups and so offer no row to drop on. The
compact layout has no headers and shows a box for this at the bottom of the list during a drag.
The accent color marks the area that receives the drop. A group is no target for
itself or the groups within it. Moving by drop into a collapsed
group expands it. Individual favorites use the same menu with **Move
to…** and **Remove from Favorites**. Feed, Topic, and Site favorites add **Edit Feed…**, **Edit Topic…**, or **Site Settings…**, which opens that item's form, and a Smart Folder adds **Edit Smart Folder…**, or **View Criteria…** in a read-only library, and has **Delete Smart Folder…** in place of **Remove from Favorites**. Removing a favorite does not
delete its target. Organization preserves the
open list and reading pane; read-only libraries can navigate and expand but
cannot change the tree.

The row of a folder has two parts. The chevron at its start expands and collapses the
folder and does not open it. Its area has the full height of the row and reaches from the
row's left edge to the name. The rest of the row, with the name and the count, opens the
folder and does not expand or collapse it. Each part is a tab stop, the chevron first.
Pointing at the name highlights the whole row. Pointing at the chevron shows only a small
tile around it. The open folder is highlighted across the whole row, as other open
Collections are, and its chevron has the accent color.

Groups expand independently, defaulting to expanded. Collapsed descendants stay
mounted inside MUI Collapse; transitions run only when reduced motion is not
requested. Expansion is local view
state keyed by library path and group ID. Filtering reveals ancestor paths to
matching descendants; a matching group title reveals its full subtree. Filtered
expansion does not rewrite saved expansion, and disables the chevrons. Each container sorts by the
[collection filter](#collection-filter)'s order, with the [folder's own count](#folder-collections).
Folders display the one count that the collection filter names. Sorting never
rewrites stored sequence order. The selectable navigation header shows the
hierarchy when the sidebar is hidden; organization controls remain in the sidebar.

The explicit [CLI upgrade](../../library_upgrade.md) validates
0.14 favorites stores and advances library metadata without rewriting flat favorites or
scanning article files. Interrupted upgrades can be retried. Older libraries
still run their required conversions before completion. Version mismatch keeps
older applications from writing upgraded libraries.

### Folder Collections

A folder is a [Collection](organization_model.md#collections-and-identity). It lists the
items that each Collection in it lists, at every depth, and its article favorites. Each item
is listed once, newest first by effective date, whatever the folder holds: Topics are not
ranked, and a History Collection adds the articles visited, without their visit dates.
Articles in Trash are left out. An unavailable favorite, and a Smart Folder with an
unavailable Topic or Tag, add nothing.

`list_folder_entities` and `count_folders` (`crates/xaga-core/src/query/folders.rs`) turn the
favorites in a folder into one test of an index row, and read the index in one scan. The
library filter uses the same test for its number of matches. A folder's number therefore
agrees with the list it opens, as for other Collections, and is never the sum of the numbers
inside it. A folder whose
count is not known yet shows no number. The interface receives only the counts. Until recovery
has recorded the Feeds of every article, the Feed files are read once and the scan runs again.
See the [design-scale measurement](../runtime/design_scale.md#folder-counts).

### Sticky group headings

In the sidebar's Favorites scrolling area, group headings at levels one through
five remain visible while their descendants scroll beneath them. Root groups are
level one. Nested headings stack below ancestors and leave as their group ends;
sibling headings replace one another. Deeper headings scroll normally. This is a
display cap and does not change the supported 24-level stored hierarchy or edits.
The behavior applies in both expandable-section and compact-selector layouts.

The existing heading controls are positioned directly, without duplicate
navigation or accessible headings. A resize observer measures their actual
heights and updates ancestor-height offsets in rem after font changes,
expansion, and filtering. It reads all heading heights before writing offsets,
reuses those measurements for ancestors, and writes only changed offsets.
ResizeObserver ignores width-only changes because group labels cannot wrap;
height changes schedule one measurement per animation frame. Opaque theme backgrounds and ancestor stacking
order prevent scrolled descendants from showing through headings. Actions and
unread counts retain their existing visibility and accessibility contracts.

Group labels stay on one line and truncate with an ellipsis. The full name
remains in the accessible button name. The label has no tooltip, because it would
repeat visible text. Resizing the Sidebar does not wrap group labels.

The five-level cap is fixed. There is no adaptive heading selection or reserved
space for favorites. A sufficiently short viewport or enlarged heading text can
therefore fill the list viewport and obscure favorites. This limitation is
available for hands-on review before choosing further overflow behavior. The
[browser workflow](../../development/browser_tests.md#sticky-group-headings) includes
a reproduction and screenshot.

## Native menu

The native macOS **Favorites** menu sits immediately right of **History**.
It always starts with **All Items**, followed by a separator when favorites exist.
The main UI supplies the same resolved targets used by the sidebar, independent
of sidebar visibility. The native menu uses the shared recursively sorted hierarchy,
matching the sidebar’s filter and order. Groups become nested submenus; empty groups contain
a disabled **No Favorites in Folder** item.
Favorite, group, title, count, and sort changes refresh the native menu;
sorting never rewrites `favorites.yaml`. Article favorites navigate into article
scope, and Site favorites use Site navigation, including empty favorite Sites.
Unavailable targets open the same **Favorite Unavailable** dialog as the sidebar;
initial collection loading produces disabled loading items instead.

Only the main window may replace these native menu items. Native menu actions
focus that window and deliver `menu:favorite` through the shared typed app-event handler.
Menu item keys identify the version of the menu that created them, preventing
a delayed action from selecting a different target after replacement. Navigation and Retry remain available in read-only
libraries; **Remove from Favorites** still requires write permission. The native menu does not read
library files or store Favorites membership separately.

The recovery walk constructs a membership set once, so its per-entity membership
lookup does not scan the ordered sequence. Article-favorite resolution reads one
membership snapshot and each referenced article file, without repeatedly parsing
the store. Normal favorite mutations and each newly transferred legacy favorite still read
or serialize the complete favorite sequence; the converter streams one source document
at a time. Those costs are governed by the number of favorites and the 12 MiB store
bound, rather than a full-corpus favorite discovery scan during normal navigation.
