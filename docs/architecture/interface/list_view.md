# ListView behavior

The ListView preserves the user's browsing context while they work. Changing an
Entry's read/unread state changes its appearance without removing it
from the current list, even when the list was opened with the Unread filter.
Assigning, recoloring, or deleting an article bookmark likewise updates the
displayed article without changing which articles are in the list, including a Site’s Saved list.
Explicit navigation, changing the filter, or the list's own refresh button establishes a
new list. Reading the open list again for another reason, such as a Feed refresh from the
sidebar, an index notification, or a bookmark import, adds new items and keeps the listed
ones that no longer match the filter, in place (`keepListedRows.ts`). This applies to
every Collection. Marking articles as read from their
[context menu](#article-context-menu) removes them.

The ListView follows the [collection
filter](../library/favorites.md#collection-filter), the one Unread, Saved, or All choice
that also filters the sidebar. It has no filter control of its own. The choice
starts at All, carries across collection changes, and is not stored in route state or
persisted as a preference. Changing it updates list membership without adding a
navigation-history entry.

Back/Forward restores collection and article selection using the current filter;
it neither restores an earlier filter nor resets it to All. An article restored
in the reading pane can therefore be absent from the filtered list, including
when opening it previously marked it read. Tag-selection history and the existing
library filter are independent of this reading-state filter.

Selecting any Collection changes the current
browsing view in `NavigationProvider` component state. It neither pushes nor
replaces a history entry. The existing article history, including any Forward
destinations, remains untouched while browsing collections.

Selecting a Topic in the Inspector uses the same selection path as a Topics
sidebar row. It works when the row is filtered out or its section is collapsed.
The reading pane keeps its item and opening context. The sidebar keeps its
current sections, scroll position, and filter.

Opening an article pushes its selection together with the collection selected
at that moment. That collection is a snapshot belonging to the article history
entry; later collection browsing does not alter it. Back/Forward restores those
saved article and collection selections, discarding the temporary browsing
selection. Article favorites open an article and therefore still push an article
selection. Browsing several Tags together, or none, also pushes a history entry.

## Selected title

The title of the selected article or annotation is heavier but no wider, as for every
[selected row](../../conventions/interface/ui_styling.md#selected-rows). A wider title could
wrap onto another line and move the rows below it. The restored list uses the same rule.

## Opening a Collection

`collectionId` in route state records the open
[Collection](../library/organization_model.md#collections-and-identity), whatever its
kind. A route without one lists All Items. An optional `isFavorite` qualifies it: when
true, the open Collection is the one in Favorites, not the one in its own list, such as
Feeds. When an article itself is opened from Favorites, the route has no `collectionId`,
and `isFavorite` qualifies `entryId` in the same way. Saved Back/Forward destinations and
the startup snapshot record the same fields.

`useOpenCollection` finds what the route opens, in this order:

1. In Favorites, if `isFavorite` is true.
2. In its own place in the sidebar. The own place of a Smart Folder and of a folder is
   Favorites. An article has none.
3. If it is in neither, Xaga opens All Items. An article stays open for reading.

The third step waits until every list that could hold the Collection has loaded, and the
header shows **Loading…** meanwhile. If one cannot be read, Xaga keeps waiting, because
the Collection is not known to be missing. The order applies to an open Collection too: one that is
deleted, or a Site that loses its last article, gives way to All Items. The
sidebar sections that indexing off hides hold nothing, so their Collections give way too.

The sidebar and the header's selector highlight only the place where this order finds
the Collection. A Feed opened from Favorites is highlighted there and not also in Feeds.
Removing it from Favorites keeps it open and highlights it in Feeds.

When an article is opened from a Feed's ListView, the history entry records that
Feed's ID as the opening context. The reader resolves the current saved Feed
preference using that ID and inherits the global default if the Feed has no
override or is unavailable. Opening through **All Items**, search, a favorite,
or a URL uses the global default. The reading pane passes one effective article
view to content loading and presentation.

The history entry also records the article view last shown, as `articleView` in
route state and in the saved history destination. Opening an article records its
default once its content is resolved, unless it is a PDF. The open article follows
changes to that default until the user switches views. Switching replaces the
current entry, so it adds no Back step and records no visit, and it keeps both the
entry's collection snapshot and the current browsing selection. Back/Forward
restores the recorded view ahead of the current defaults. A saved destination
without a view uses the opening Feed's preference, then the global default, and
stays unrecorded until the user switches views. Opening an article from a list starts
in its default view, except from a [History Collection](#reading-history-collections).

Whenever the effective view is Reader and the article has no body, the reading
pane downloads it, including after Back/Forward and from the restored list.
The pane reports loading until the download ends or the user stops it. An article in Trash or in a
read-only library shows the downloaded body without saving it.

When Back/Forward restores a selection present in the filtered ListView, scroll
that entity into view once, after the restored collection has loaded. Scrolling does not
move keyboard focus. If the entity is excluded, leave the
list unchanged. Clicking an entity and subsequent article rendering or metadata
updates do not trigger list scrolling. Up/Down navigation retains its existing
scroll-and-focus behavior.

Removing a favorite does not close or clear the list opened through it. The exceptions
are a Smart Folder, which is deleted with its favorite, and a Site without articles,
which has no other place.

These are expected Xaga interactions to preserve when changing list loading,
state-event handling, or navigation. They do not specify behavior for deletion
of the underlying content.

## Topic sort button

A Topic's ListView header has a sort button immediately before the Edit button
(`TopicSortButton.tsx`). The two share one capsule. While the Sidebar is hidden, it
stands to the right of the header's **New**, **Refresh library**, and **Sidebar**
group. Its menu offers **Most
Relevant** and **Most Recent**, with a checkmark on the current sort. Other lists
have a fixed order and no sort button.

## Collection Edit button

The Edit button in the ListView header is the one place that offers every action
on the open collection except the [footer's bulk actions](#footer-bulk-actions). Both
remain when the Sidebar is hidden. It
appears for a Feed, Topic, Site, and Smart Folder, and, with indexing on, for a
History Collection and a Tag list that selects exactly one Tag. A list of several Tags, or of none, has no
Edit button. Each Edit dialog offers a **Favorite destination**:

- Feed, Topic, Site, and Tag: **No Favorite** removes the favorite and a folder
  moves it. Feed and Topic also offer Delete, and a Tag offers rename, merge, and
  Delete with the confirmations of its row menu (`EditTagDialogs.tsx`). A Tag also
  offers **Export Articles…**, which leaves the form open.
- History Collection: a name, a Favorite destination, and **Remove from
  Favorites** while it is a favorite, the shape of the Site dialog
  (`EditFavoriteDialog.tsx`).
- Smart Folder: its criteria (read-only in a read-only library), a destination
  that moves it within Favorites, and Delete, which removes the definition with
  its favorite. It has no **No Favorite**, because it exists only in Favorites.

Read-only libraries disable every change. Exporting a Tag changes nothing and stays
available.

## Footer bulk actions

The ListView footer holds the actions that apply to the whole list. In Trash it
shows **Empty Trash…**, styled as destructive, where other lists show **Mark All
Read**. Imported also shows **Clear All Imported…**, which [takes the listed articles out of
it](../library/organization_model.md#imported). An article-scoped list has no footer. The footer stays at the bottom while the
list is empty or loading. Add later bulk actions to the footer.

**Mark All as Read** in a Collection's [Sidebar menu](app_layout.md) marks what
opening the Collection would list.

## Article context menu

An article in the ListView opens a context menu (`ArticleContextMenu.tsx`) as a
Sidebar collection does, without selecting or opening the article. It offers:

- **Mark as Read** or **Mark as Unread**.
- **Mark This and Above as Read**, which marks the article and the unread articles
  above it in the displayed order, including those that are not rendered. It leaves
  annotations, their parent articles, and articles in Trash unchanged, and is
  disabled when there is nothing to mark. It uses `mark_entries_read`, as **Mark All
  Read** does.
- **Add to Favorites…** or **Move in Favorites…**, absent while indexing is off.

Under Unread, the first two remove the articles that they mark, because the user is done
with them. Each row first shows for 0.8 seconds that it is read, then
[closes](../../conventions/interface/motion.md). An article that could not be saved, was
already read, or is marked as unread again before then stays. The next article stays in
view and takes the focus. Other ways to mark articles as read keep them in the list. An
article-scoped list ignores the filter and keeps its article.

While the menu is open, an accent outline marks its article, as in the
[Sidebar](app_layout.md).

A read-only library disables every item. Annotations, articles in Trash, and the
restored list have no context menu.

A date heading opens a menu with **Mark Above as Read**, which marks the unread
articles above the heading and none below it (`DateGroupContextMenu.tsx`). The first
heading has nothing above it and has no menu. The heading is still not a tab stop.
From the keyboard, **Mark This and Above as Read** on the last article above the
heading marks the same articles. **Mark Above as Read** keeps them in the list.

## Date and site

The line below a row's title shows the date and, for an article, its site. It never wraps.
When the text does not fit, it ends with an ellipsis, so its length does not change the
row's height. An article in Trash also shows **In Trash** on this line. That label stays whole, and
the date and site give up the space. Screen readers get the whole text. The live and the
restored list share these rules in `EntityList.module.css`.

## Date groups

A ListView ordered newest first by effective date groups its rows by calendar
day: Feeds, Sites, All Items, Tags, Smart Folders, folders in Favorites, and Topics sorted
by **Most Recent**, including when it is the fallback while relevance ranking is
unavailable. A History Collection groups its rows by the day of the visit that
lists each one, and [Imported](../library/organization_model.md#imported) by the day of the
import. Trash, article-scoped lists (passage order), and a Topic sorted by
**Most Relevant** show no headings.
`isDateOrdered` in `src/components/list/dateGroups.ts` decides this for both the
live and the restored list.

`groupByLocalDay` splits the displayed rows, in their existing order, into runs
that share a local calendar day, using the date that orders each row
(`getEntityDate`, see [Entry timestamps](../runtime/entry_timestamps.md)). The
label is the date in the user's locale, with the year when it is not the current
year. Rows without a usable date form a final **Undated** group. Grouping
changes neither order nor membership; it recomputes from the displayed rows when
the collection, filter, or sort changes, so a filter that removes every row of a
day removes its heading.

`groupByListedDay` groups a History Collection or Imported. It labels visits and imports
made today or yesterday **Today** and **Yesterday**, and earlier ones with the calendar date.
Rows keep showing the article's own date. The labels update when the local day
changes while the list stays open. The rows of the previous list, displayed until
the list loads, have no such date and show no headings. An open Imported list reads again
when an import ends.

The list renders with `GroupedVirtuoso`, which keeps virtualization and pins the
current heading until the next group replaces it. A heading is an `h3` in the
secondary text color, semibold at the macOS regular size (`0.8125rem`), with the
rows' inset rule below it, so it reads quieter than the list title and the row
titles. A screen reader finds it in reading order. It is not a focus stop: Up/Down moves
between rows across day boundaries, and rows reserve `scroll-margin-top` for the
pinned heading so a focused row stays visible. Selection, keyboard navigation,
and scroll restoration continue to use row identity, which the heading does not
change. The restored list groups its rows by the date in the snapshot, or the visit
in a History Collection, with the same functions, so a restored view shows the
headings of the live view.

A list without headings has `0.5rem` above its first row (`FirstRowSpace.tsx`), the same as
at the row's sides, so the fill of a selected row does not touch the header. The space
scrolls away with the rows.

## Annotation selection after edits

Recoloring a selected annotation replaces its ID in the current route. Deleting
it clears `annotationId`, leaving its parent article selected. Both operations
replace the current history entry and preserve the article URL, presentation,
list scope, and filters. They do not add a Back/Forward step.

The same selection rule applies in article-scoped, All Items, Feed, and Topic
contexts. Unselected annotations and late events for a previous selection do
not change the current selection. A replacement must belong to the selected
parent article. Non-article-scoped lists update or remove the affected entity
without reloading membership; article-scoped lists retain their authoritative
refresh and passage ordering.

Relevant code: `src/components/list/EntityList.tsx`,
`src/components/list/useEntityListData.ts`,
`src/hooks/useRouter.tsx`, and `src/components/sidebar/FavoriteList.tsx`.

## Tag browsing

The Tags sidebar section and the Tags options in the existing selectable header
share the route's selected tags. One Tag is a Collection, opened by its `collectionId`
like any other. `tagIds` holds several Tags browsed together, or none. A sidebar tag row
opens one tag, and choosing the selected row keeps it
selected. The sidebar row is a collection row like a Feed's, with `aria-current`
and no checkbox. The header keeps its multi-select options, so choosing a second tag there browses both. Multiple selections intersect: each article or annotation
must directly carry every selected identity. Parent and annotation assignments
are never combined. An empty selection in Tags browsing has the same mixed
Entry/Annotation membership as All Items under the current filters.
With tags selected, Unread shows only unread articles carrying the selected
tags. All and Saved return the same rows because every result is tagged.
Selecting an article uses normal Article navigation and retains the selected tag set. Back/forward navigation
restores that set; it is not a library setting.

Sidebar tags sort alphanumerically by their current display names, ignoring case
and ordering numbers naturally (Tag 2 before Tag 10). Sorting changes the display order, not the order saved in the registry.

The header menu remains open while toggling Tags, applying each choice
immediately. Choosing anything other than a tag closes it and leaves Tags browsing.
Sidebar rows expose their selected state through `aria-current` and keyboard
activation; the header uses MUI's keyboard-operable multi-select options.
Browsing is available read-only.

Labels come from the current library registry. Renaming a definition updates its
label without changing the selected identity or reloading list membership. When several
tags are selected, one that is absent from a registry refresh displays “Unavailable Tag” and remains
deselectable; it is never displayed as an internal ID or silently converted to
an empty selection. A new query with an unavailable selection returns no rows. A single
open Tag that is absent gives way to All Items, as any other Collection does.
Definition snapshots are session UI state, not a persisted name cache. The
explicit Delete action removes the ID from several selected tags while retaining the
current list and reading pane selection. Deleting the only open Tag opens All Items and
keeps the reading pane selection. A pending query for the previous selection is discarded. The next explicit
navigation, filter change, or refresh queries the remaining set, or all items
under the existing filters when it is empty. See the [deletion selection
contract](../library/organization_model.md#delete).

Reading/color events update displayed articles without removing them. Assignment
changes and index notifications do not reload Tags list membership. Changing
the selected set, an available reading-state filter, or explicitly refreshing
establishes a fresh list. Feed refresh notifications also preserve the active
Tags list. Results for a previous collection or selection cannot replace the list for the current one.

The selected combination's unread count remains available through the query API
and navigation provider. The sidebar and ListView header do not display it.
The count uses the intersection independently of the reading-state filter,
counting each matching Entry once. Index-drain and unread events refresh it with
debouncing; results from earlier selections are discarded.

See [Tag query API](../library/tags.md#tag-query-api) and
[query scaling](../runtime/design_scale.md#tag-query-scaling).

### Tag favorites

Opening a tag favorite, from the sidebar, the selectable header, or the native
menu, opens the same Collection as choosing the tag's sidebar row does. A
favorite whose tag is retired stays as a
"Favorite Unavailable" row until the user removes it. See
[Tag favorites](../library/favorites.md#tag-favorites-025).

## Narrowing a collection

The ListView header has no text or tag filter input. The reading-state
[collection filter](../library/favorites.md#collection-filter) and the sidebar's
[library filter](../library/favorites.md#library-filter) narrow a Collection's rows.
Tag browsing selects tags, and search finds articles; none of them keeps ListView
filter state. A startup snapshot stores no ListView text or tags. Opening a library
with a snapshot saved by an earlier version restores its supported view state and
ignores any saved ListView text or tag filters.

Aborted or superseded queries cannot replace a newer collection or filter result.

## Lists that cannot be read

A list that needs the library index explains why the index cannot serve it, and a failed
read offers **Retry**. A read that only lost its files to routine index maintenance is
[repeated first](../runtime/index_access.md#failed-reads) and is not a failed read. In
both cases the ListView keeps the rows of the open list. It removes rows of a list that
was open before, and does not say that the open list is empty. [Index
access](../runtime/index_access.md#what-the-ui-shows) describes each state.

## Article favorites

Opening an article from Favorites opens it for reading and lists the article and its
Annotations (`isFavorite` with `entryId`). The list contains the article
first, then its annotations in passage order. Selecting an annotation opens its
parent article and scrolls to that annotation without changing the list target.
Opening another article, from Related or Search for example, switches the list to All Items.
Removing a favorite or changing reading state preserves the open list and reading context.
Returning later, with Back, to an article that is no longer a favorite opens it beside All Items.

Passage ordering resolves stored text segments and their zero-based occurrences
against the rendered full body (or summary only when the body is absent), using the
reading pane's per-text-node, non-overlapping occurrence convention. Multi-segment
annotations sort at their earliest resolved segment, even if another segment fails
to resolve. Annotations with no resolved segment appear last, without a guaranteed
order among them. Creation, edits, replacement and removal refresh the scoped list
from the article file. Reading-state filters and
Mark All Read are omitted in this scope. Selection and keyboard movement use the Annotation ID when an Annotation is selected.

Favorite articles appear alongside favorite Feeds and Topics, including in the
selectable header when the sidebar is hidden. Article favorites display no count and sort
by title. A folder [lists and counts](../library/favorites.md#folder-collections) those in it.

## Nested Favorites navigation

The sidebar and hidden-sidebar selectable header project the central favorite tree.
The header offers each folder in its place above its contents. Selecting a folder or a
descendant uses its identity and existing navigation behavior. The header provides
navigation, while group creation and organization use the sidebar. Unavailable
references keep **Retry** and **Remove from Favorites**. See
[nested favorite groups](../library/favorites.md#nested-groups-015) for filtering, counts, and sorting.

Opening a [folder](../library/favorites.md#folder-collections) lists its items under the
current collection filter. It has no sort button and no Edit button; its actions are in its
Sidebar menu. Adding a favorite to the open folder adds its items. Removing one keeps the
listed rows until the list is opened again, the filter changes, or the user refreshes.
Renaming or moving the folder keeps it open. Deleting it lists All Items and keeps the
reading pane's item.

## Smart Folders

Opening a Smart Folder favorite lists its evaluated members under the current
collection filter, which opening it does not change.

Membership is fixed until the user changes a filter, refreshes, saves the
folder's criteria, or a Feed refresh reads the list again, which only adds rows. Reading
and color changes update the displayed rows.

Deleting or merging a Tag updates the folders that reference it, and the list of
folders refreshes when the Tag changes. A folder left with no criteria lists every
article and annotation. A folder with an unavailable Topic stays selected and shows
an Error state in place of rows. A folder also shows it while one of its Tags is
being deleted, or when `smart-folders.json` was edited to name an unknown Tag. A
folder whose Tag is being merged stays available, by the
[selection rule](../library/tags.md#tag-query-api) that Tag browsing uses. The reading pane keeps its item. Removing the open folder lists
All Items and keeps the reading pane's item. Back and Forward return to the Smart Folder
that an article was opened from. If it has been deleted, they open the article beside All
Items.

## Reading History Collections

History is opt-in for each library. Today, YTD, and prior-year Collections use
local calendar boundaries. Last 7 Days and Last 30 Days use elapsed time.
Each result is ordered by the article’s latest qualifying visit. History
Collections follow the collection filter, so Unread lists visited articles that were
marked unread again. The library filter's words apply to the History Collection like any other filter.

Unread takes the unread visited articles from the index and reads only their files. An
article is listed when its file also says that it is unread. One just marked unread can
be missing if the Collection is opened before the index applies the change. An open list
is not read again when the index or the counts change. While the index is unavailable or
lacks rows, or if reading it fails, the list reads the file of every visited article.

Under All with no library filter, a Collection also lists its articles that are in
Trash, with **In Trash** on the row, as other lists show an article moved while they
are open. Opening one offers **Restore**, and Mark All Read skips it. Unread, Saved,
and the library filter leave out articles in Trash. Emptying Trash takes an article
out of History.

Opening a History Collection or favorite changes the browsing view. Opening an
article from it preserves that origin on the route, including during saved
Back/Forward traversal. That origin suppresses recording even if the sidebar
selection changes before the article finishes opening. An in-article link opens
its destination as an ordinary visit. A link to a section of the open article
scrolls to it and records no visit. Saved traversal resolves local identities
and skips missing or trashed targets. The saved cursor carries across launches.

Each visit records the article view shown. Switching views in the open article
records another visit, at the time of the switch, so the article is listed at that
time in that view. An article opened from a History
Collection, including from its restored list, starts in the view of the visit
that places it there, so two Collections can open it in different views. A visit
without a view uses the default. Switching views in an article opened from History
changes its Back/Forward destination and records no visit. A displayed Collection
keeps its rows; opening one uses a view recorded since the list was read. See
[Reading History](../library/library_layout.md#reading-history) for the saved file.

Settings **Clear History…** deletes saved visits and Back/Forward destinations and
keeps the current view open. **Clear Website Data…** clears the separate
[website data](../security/fetching_remote_content.md#clearing-website-data). Turning recording off retains saved History and hides the sidebar
section and its favorite targets.

## A newly added feed

Add Feed returns the feed's articles with the feed when indexing is on and the
feed is new, or when the user retries a saved feed whose first refresh failed.
The command builds them from the feed's saved Atom, identified by their saved
Entry IDs, in the usual sort order. It omits an article whose Entry file is no
longer in the library, as in Trash, and lists each article once. The articles are
unread, uncolored, and not favorites, and an article already in the library can show
this way until the list is next read from the index.

`AppLayout` holds them with the feed's ID when it selects the new feed and passes
them to `EntityList` and `useEntityListData`. The list shows them in place of an
index read, with the current filter; Saved matches none of them. Selecting another
collection, changing the filter, or refreshing ends this display and reads the
list from the index, with the saved articles below filling in for any it lacks.
Opening one of these articles works before it is indexed because it opens by its
saved Entry ID. When the library filter has tags, the feed list reads the index for
article tag IDs.

`AppLayout` also saves the returned articles in the IndexedDB view-state store,
separately for each library and feed and apart from the startup snapshot. When the
list is read from the index for that feed, each saved article the index has uses
the index's information, and each it lacks stays as saved, placed by its saved
neighbors. The filter uses the Saved state supplied by Rust for both sets of
articles. Once the index has every saved article, the saved copy is removed
and the list is the ordinary index read. A missing or unreadable copy is a cache
miss, and the list is read as usual.

Re-adding a feed that is already saved refreshes it and returns no articles, so
its list is read from the index as before. Indexing off also returns none and
browses from files.

## Last list viewport

The main WebView saves the last displayed viewport in the IndexedDB view-state
store. With **Keep main window state between launches** enabled in Privacy
settings, the main WebView uses a dedicated store across launches. The key
includes the open library's directory name and path so libraries with the same
name keep independent snapshots. Switching libraries restarts the
app. A snapshot belongs to the platform and list query that supplied its rows.

Each snapshot replaces the previous one for that library. It contains the
[route's Collection](#opening-a-collection), effective filters and Topic sort, selected article and annotation
IDs, and the first rendered row's identity as the scroll anchor. It keeps up to
100 ordered rows from the rendered range. Row summaries contain list display
fields and the parent article ID for annotations. Titles are capped at 1,024
characters. The snapshot contains no article bodies or article URLs.

The cache is derived from accepted list results and the displayed context.
Missing, invalid, or unreadable snapshots are cache misses. Cache failures
leave ordinary browsing available.

### Restoring a view at startup

After the library startup gate permits browsing, the main shell opens while
an enabled index is initializing. The main WebView reads the open library's
snapshot once and applies its filter to the sidebar and the
ListView. It shows the rows of a matching snapshot, or the message of an empty
list if there are none, and defers the live list query until initialization
settles. The restored list usually equals the live one, so nothing in it
says that it was restored. Without a snapshot the list shows
**Initializing list…**. **Updating…** shows at the bottom of the sidebar until
the check ends, except in a read-only library. An index rebuild and the setup of the
search model take its place while they last.

Restored rows open the current stored article by ID. An unavailable file is
reported in the reading pane. Activating a restored row does not fall back to
loading the publisher URL. Restoring the list of a favorite article also opens the
article, in the same way.

When the live query settles, Xaga compares the restored viewport with the fresh
list for the same collection, filters, and effective sort. It locates the
snapshot’s anchor in the ordered list result and compares only as many rows as
the snapshot has. Changes outside that window have no effect on the
comparison. The existing list query still materializes its normal result.
Changing collection or filters discards the comparison.

When the rows match, **Updating…** disappears and the live list replaces the restored one without a notice,
after any scroll ends. It keeps the scroll position and focus. If the rows differ,
**Update** appears at the top of the sidebar, or above the restored rows when the sidebar is hidden or shows the read-only lock. Activating
**Update** applies the checked result without writing to the library, keeps the
article open, and restores the selection and current scroll anchor if present
in the new list. If the check fails, the restored rows stay visible with **Retry**. If the
index cannot be used, its notice appears above the restored rows instead of **Retry**.

Topics use **Most Recent** while similarity ranking is unavailable. The sort
button still opens its menu, where **Most Relevant** is disabled with the reason
below it. When ranking becomes available, the menu enables **Most Relevant** without
changing the selected sort.
Indexing-disabled startup uses the ordinary file-backed list.
