# Inspector

One shared Inspector provides Related, Topics, and Tags views for Articles, stored PDFs
with a resolved Entry, and Annotations. A PDF uses its Entry as the Inspector
target in both inline and external presentation. The Tags view uses searchable
selectable chips for [direct assignments](../library/tags.md#entry-assignment-api).

## Target and view state

`EntityView` derives the Article panel target from the reading pane route's Entry ID
and owns the drawer target as an Entry ID with an optional Annotation ID.
Article navigation selects the Article. Annotation navigation selects and
scrolls to the passage without opening the Inspector drawer; the reading pane and
Article panel retain the parent Article. Selecting an Annotation within the
already displayed Article preserves its resolved URL and presentation rather
than clearing and restoring the URL, so passage navigation does not reload the
reading pane. Annotation list rows carry their parent Article URL through navigation,
so changing Articles does not first render the reading pane without a URL and then reload it when the URL arrives.
Opening Annotation inspection requires
the explicit Inspect action. Navigation may update an already-open drawer's
target, but does not open a closed drawer. Opening the
Inspector from the Annotation color tooltip explicitly targets that tooltip's
Annotation without navigating or changing list scope. The tooltip saves pending
edits before opening the drawer; a failed save leaves it open and reports the
error. Opening the drawer preserves the tooltip in place behind the modal
backdrop. Drawer interaction and focus changes do not dismiss it. Close and backdrop click handlers identify those events as drawer actions even
after dismissal, preventing the same click from also dismissing the tooltip. Closing the
drawer restores focus to its tooltip opener when available, with the reading pane as
fallback. The tooltip remains visible after the drawer closes; a subsequent
click outside it dismisses it normally. Deleting the Annotation removes its
retained tooltip without saving it.
Read-only inspection does not save. Uncolored text selections do not offer the
Inspector action until a color has been assigned.

The drawer has one visible heading identifying its target: Annotation details
or Article details. The shared content does not repeat that heading inside
the drawer. The Annotation drawer remains scoped to its Annotation, without a
control to switch to Article inspection. After a saved recolor replaces an Annotation, the replacement event supplies
the old and new IDs so inspection follows the new Annotation; removing the
inspected Annotation returns inspection to the parent Article. Navigation to a
different Article or Annotation resets the drawer target to that navigation context.
Whether the article was opened from Favorites (`isFavorite`) does not affect the target. Related uses the
inspected entity's ID and retains its ranking and entity-selection navigation.
Related lists Articles and Annotations only. Its query excludes Topic and Feed
rows before applying the 12-result limit, so Related still shows 12 eligible
matches; similar Topics appear in the Topics view.

Topics searches stored Topic embeddings using the inspected entity's vector.
It lists each Topic at or above `inspector_topic_similarity_threshold` in
descending similarity order, showing only its title. This read-only
`settings.json` option defaults to 0.8. A Topic's own list uses that
Topic's saved threshold instead. The query distinguishes an unavailable vector from
an empty match list. The panel displays loading, unavailable, and empty
states and sends query failures to the app-wide error sink. Like Related,
Topics subscribes to embedding changes when inspecting a trashed article.
Selecting a Topic changes the browsing collection and closes a drawer if used.
The search counts and ranks vector-bearing Topic rows only. End-to-end latency
at the design scale has yet to be measured.

`EntityView` owns Article and Annotation view selections and drawer visibility
independently of reading pane reload revisions. Each view selection lasts for the
app session across navigation, drawer reopening, and resizing. Changing the
Annotation drawer's tab does not change the Article panel's selected tab. This
state is not a library setting and is not persisted. Showing the panel is an
[app setting](#show-and-hide-the-panel). Opening, closing, showing, or hiding the
Inspector does not navigate or remount the reading pane.

The tab panels keep their children mounted while the Inspector remains open.
Switching tabs hides content without resetting its local state or restarting the
target lookup. The lookup depends on the inspected entity’s ID. Changing that ID resets the
child state so data from one Article or Annotation is not shown for another.

## Responsive presentation and keyboard access

The Inspector is hidden when document indexing is off.

For Article inspection, a `20rem` panel sits beside the reading pane at
reading-pane container widths of at least 700 CSS pixels. Below that boundary, the
Inspector opens in a right-hand drawer of the same width. The
breakpoint measures the reading pane container rather than the browser viewport.

The article toolbar has the **Article details** button at every width. Beside the
article, it shows and hides the panel, is pressed while the panel is shown, and keeps
the focus. Below the boundary, it opens the drawer. It is absent without an Entry, with
document indexing off, and when the download can't be displayed.

For an Article in Trash, the panel and the drawer show the same content. Related uses the
saved article's vector and can include its own annotations. Tags shows assigned chips with
assignment changes and tag creation disabled. An open drawer closes when its Article moves
to Trash.

### Show and hide the panel

`show_inspector` in `settings.json` records whether the panel is shown, and defaults to
true. `AppearanceProvider` loads and saves it as it does Show Sidebar. `showInspector` is
undefined until it loads, and `EntityView` renders neither the panel nor its button before
then, so a hidden panel does not appear at launch. Only the button beside the article, and
its [context menu item](app_layout.md#article-context-menu-in-the-reading-pane), change the
setting. Opening or closing a drawer does not.

The article takes its final width in one step when the panel starts to move, and only the
panel animates, by its `transform`. Animating the article's width would lay it out on every
frame. The panel's content keeps its full width throughout. A hidden panel stays mounted,
and is inert and hidden from assistive technology.

Annotation inspection always opens the shared Inspector in the right-hand
drawer, including when opened from the Annotation tooltip on wide layouts.
The drawer overlays the main window. The Article panel and tooltip remain
mounted in place; opening it does not change their content, reading pane geometry,
or reading position. Both presentations share the Inspector implementation,
with explicit Article and Annotation targets. Resizing
does not move an inspected Annotation into the panel. Closing Annotation
inspection leaves the existing Article panel in place.

Tabs support keyboard switching. Below the boundary, the toolbar button identifies a dialog
and exposes its expanded state. The drawer has an accessible name, a Close
action, Escape/backdrop dismissal, and focus containment. Closing returns focus
to the article-toolbar opener, or to the retained tooltip opener after opening from
a tooltip, with the reading pane iframe as fallback. Resizing an Article drawer to the
wide layout closes it and focuses the selected panel tab, or the toolbar button when the
panel is hidden.

A secondary click or Control-click in the panel or the drawer opens no menu where the
system would offer Back and Reload, which act on the web view that holds the app. This
covers blank space, the drawer's heading row, and controls without a menu of their own,
such as the tabs and the rows of Related and Topics (`preventSystemMenu` in
`EntityView.tsx`). Text fields and selected text keep the system menu, including a word
that WebKit selects because of the click. The tabs' labels cannot be selected, so a click
on one opens no menu either. A tag that can be edited opens its own
[context menu](../library/tags.md).

The inline Inspector stays mounted at its full content width when Search opens.
Search slides over and clips it inside an overflow-hidden container, keeping the
Article pane stable throughout the animation. While the panel is hidden, the article
[makes room for Search](app_layout.md) in one step.

The shared drawer slides in from the right only when
`prefers-reduced-motion: no-preference` matches. Otherwise it opens without
animation. The tab indicator uses the MUI theme's transition when motion is
permitted and switches without animation otherwise. Topic row rearrangement
follows the same motion preference, per the
[motion convention](../../conventions/interface/motion.md).

## Comments and colors

The reading pane’s bookmark button opens a pop-up with the whole-article
comment above the bookmark palette. Both controls use the reading pane’s
Entry, including stored PDFs in inline or external presentation. The comment
is available with or without a bookmark. The palette uses the existing
bookmark operations and follows bookmark events for that Entry.

The annotation pop-up edits the comment and color of its passage. Recoloring
replaces the Annotation and preserves its saved comment. The replacement event
updates the passage selection, retained pop-up, and any Inspector targeting the
old Annotation. Removing the passage marking deletes that Annotation and returns
inspection to the parent Article. The reader updates the marks in its existing
document, and the open list retains its membership.

Both comment fields use the same editor. Leaving the field or closing its
pop-up commits the draft to the original target. Escape restores the value
from when the field received focus. A passage comment write uses the parent
Entry’s writer lane and requires the Annotation ID to still exist. Failed
writes report the error and retain the saved value. In a read-only library,
the pop-ups display saved comments and colors with writes disabled.

## Color palette layout

The shared Article/Annotation palette uses the trash-can icon to
delete the highlight or bookmark. Its swatches slightly overlap when the confirmation
label is shown. The label uses its natural content width so the
full text remains visible. The base layout already uses the compact spacing; it does not depend on animation. Label expansion, swatch spacing transitions,
and hover scaling animate only under `prefers-reduced-motion: no-preference`;
reduced-motion or unsupported media queries retain the same complete layout
without transitions.
