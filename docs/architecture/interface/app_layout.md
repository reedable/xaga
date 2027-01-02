# App layout

`src/layout.css` owns window content widths, bounds, and responsive thresholds as
CSS custom properties in `rem`. Styles consume these properties directly;
`getLayoutWidth` reads their rem values for JavaScript interactions. Browser
geometry is converted using the current document root font size. Generated
article HTML includes the same stylesheet: article content has a `42.5rem`
maximum, and horizontal padding derives from the difference between that maximum
and the `46.5rem` reading-pane maximum.

## Sizing units

The interface is sized in `rem`, designed at a 16px root font size, so text,
icons, controls, and spacing follow the root size together. Stylesheets and
inline styles are written in `rem`. MUI writes many paddings and sizes in px, so
`src/theme/remStylePlugin.ts` converts them where Emotion generates CSS,
including `sx` and `styled` rules.

These stay in px:

- borders, outlines and their offsets, shadows, corner radii, and lengths of 1px
  or less;
- the title bar and the space it reserves for the macOS window controls, which
  do not scale;
- article content, whose size the reader's appearance settings control.

The plugin converts `sx` values too. Pass a length measured in px through an
inline `style`, which it leaves unchanged.

## Window

The native main window has a minimum content size of 320 × 256 logical pixels,
configured in Tauri. Native window dimensions are independent of WebKit root font
scaling. `main_window_layout` verifies the Cocoa constraints and resizing at both
minimum dimensions without opening an account or library.

That minimum size at a 16px root font size is the highest magnification the
interface supports.

`AppLayout` retains independent Sidebar and EntityList widths in refs, in rem.
Sidebar starts at `15rem` and ranges from `15rem` to `22.5rem`; EntityList starts
at `20rem` and ranges from `20rem` to `30rem`. On iOS, where the root size is larger,
EntityList starts at `17rem`, which is also its minimum. Changing one never changes the
other. The shared `ColumnResizeHandle` reads defaults and bounds from CSS and
supports pointer capture, arrow keys in `0.0625rem` steps, Home for minimum, and
End for maximum. Pointer widths use the same increments. The focusable vertical
separators expose their names, controlled columns, bounds, and current values,
with visible keyboard focus.

During pointer dragging, the handle records the latest width and schedules one
animation-frame update to the column's CSS custom property and accessible value.
The last update is flushed on release, cancellation, or lost pointer capture.
Keyboard changes apply immediately. Width changes do not update React state or
rerender the app tree; each column's CSS property controls its own flex width.
Refs retain widths when Sidebar temporarily unmounts. Sidebar visibility follows
the Show Sidebar preference; window width does not automatically hide it.
The Sidebar's button group runs the **New** menu, **Refresh library**, then the **Sidebar** toggle. With
the Sidebar hidden, the List View header shows the same three in its own button group.
To their right, at the end of the header, a separate group holds the buttons of the open
collection: the sort button for a Topic and the Edit button when the collection has one.
That group stays in place when the Sidebar shows or hides. The library's group opens and
fades in while the Sidebar closes, with the same timing (`useLayoutMotion`), and does the
reverse while it opens. The collection's group grows and shrinks the same way when
another collection has different buttons, and the library's group follows its edge
(`ToolbarButtonGroup.tsx`). Every **New**
action opens its dialog without showing the Sidebar, so `AppLayout` owns the actions
and their dialogs. The toggle and the View menu item write the same preference, and
`set_show_sidebar` updates the menu checkmark. Only one toggle is mounted at a
time, so a keyboard press hands focus to the toggle that mounts next.
Existing height-dependent Sidebar rendering and the hidden-Sidebar collection
selector are retained. The selector is a multiple-choice
[`Dropdown`](../../conventions/interface/ui_styling.md#dropdowns).

`SidebarProgress` shows one background task at a time below the Sidebar's lists: an index
rebuild, then the setup of the search model, then **Updating…**. The lists give up the
space and take it back when the work ends. In a window too short for the rows above, the
status stays at the bottom edge and covers them. It has the role `status`, and changing
counts and bytes are not announced. Nothing shows it while the Sidebar is hidden.

`--traffic-light-width` reserves the start of the window's top row for the window buttons.
No control, icon, or text shows there, whichever column is first and whatever state it
is in.

Feed, Topic, Site, Tag, History, and Favorites rows in the Sidebar have no actions
button. A secondary click, Control-click, or the Menu key or Shift+F10 on the
focused row opens a context menu (`useRowContextMenu`) at the pointer or the row,
without selecting the row. An accent outline marks the row while its menu is open
(`data-menu-open`). Escape or an outside click closes it and returns focus
to the row. An article in the ListView opens its own
[context menu](list_view.md#article-context-menu) the same way. The menu of a
collection is a convenience that offers no action that deletes a
collection. The Edit button offers its other actions on the open collection, and the
[ListView footer](list_view.md#footer-bulk-actions) offers its bulk action.

**Mark All as Read** is in the menu of every Collection except Trash, including
favorites, Smart Folders, and folders in Favorites (`useMarkCollectionRead`). It is the only item for All Items,
and for a History Collection while indexing is off. Imported also offers **Clear All
Imported…** (`useClearImported`), for the articles that opening it would list. It marks the articles
that opening the Collection would list under the current
[collection and library filters](../library/favorites.md#collection-filter), without
opening it, and saves them with `mark_entries_read`. A read-only library disables it, as
does a complete index that counts nothing to mark. The menu of Trash offers only **Empty
Trash…**, with the confirmation of the [ListView
footer](list_view.md#footer-bulk-actions) (`useEmptyTrash`).

The remaining `ReadingSpace` container has a zero minimum width so flex content
cannot impose its intrinsic width on the surrounding columns. Its inner width,
excluding its border, determines both reading-pane and Search presentation.
ResizeObservers track column resizing, window resizing, and root font scaling.
The measured container remains independent of drawer widths, so opening or
closing a drawer does not change the budget or cause presentation oscillation.
`ReadingSpace` permits overflow so the fixed article drawer and backdrop can
cover the columns; individual reader and Search surfaces own their clipping.

Below `20rem` of available inline space, the reading pane uses a right modal
drawer with a `20rem` minimum and `46.5rem` maximum. Equality presents it inline.
One permanently mounted, nonportaled Modal host contains the reading pane in
both presentations. Positioning, visibility, and modal behavior change; its
component subtree, DOM parentage, reader state, and hooks remain in place.
The `EntityView` flex item has a zero minimum height so a populated Inspector
scrolls within the window rather than stretching the reading pane and outer page.
Dismissal hides the toolbar along with the article. A visible close button,
Escape, and backdrop click dismiss the drawer. The underlying columns are inert
while it is open, and focus remains within the topmost modal surface.

The drawer slides in from the edge of the window and back out with the timing of
`useLayoutMotion` (`useSlideArticle.ts`), on macOS and iOS. An article that is already on
screen when the window gets narrow does not slide. The router changes the article in a
React transition, so the drawer opens in one too; otherwise it would show the previous
article first. The pane says that an article is loading only after 300 ms.

On iOS, the article is either beside the list or over the whole window, never in a drawer
that covers part of it. When it is beside the list, the button to the right of Search
opens it over the whole window, and so does a left swipe on the list, even with no article
selected. That button is then Close, and a right swipe on the article or Escape also
closes it. Focus returns to the button if it opened the article, and otherwise to the
list. A narrow pane has no such button, because its drawer has Close in its title bar.

`AppLayout` owns article visibility outside router state. `ReadingPaneContext`
passes content activation from navigation actions, including reselection of the
current Entry, without adding history. Entry, annotation, article-favorite, and
URL actions show their content in the current presentation. Narrowing with
content selected opens the drawer; widening shows it inline. Back and Forward
use the existing router behavior while retaining an open drawer. Presentation
changes and dismissal do not change selection or history. On dismissal,
EntityList focuses the selected article, scrolling its virtualized entry into
view if necessary; an unavailable entry falls back to its focusable header.

Search and article/annotation details use modal surfaces above the article
drawer. Escape closes the topmost surface first. Address editing and Find
consume their own Escape events. The HTML reader accepts Escape messages only
from its own iframe, closes Find or the annotation tooltip first, and otherwise
forwards the key through its persistent parent hierarchy to modal handling.

At least `45rem` of reading space keeps Search inline at `20rem`; below that,
Search uses a right modal drawer. `SearchPanel` renders separate inline and drawer
result subtrees, with the drawer retained while closed. Their local input drafts
are separate; the committed search query belongs to the router. Presentation
changes do not change the selected collection or article. Inline Search expands
over the Inspector inside an absolutely positioned, overflow-hidden container.
Its 300 ms expansion uses the existing easing when motion is permitted; reduced
motion opens immediately. The Inspector remains mounted at its full content
width. The Article pane keeps the same position and width throughout the slide.
While the Inspector is hidden, the article instead gives up the same `20rem` in one
step when Search opens, and takes it back when Search closes. `AppLayout` tells
`EntityView` when Search is open inline (`searchBeside`).
Inspector responsiveness remains owned by `EntityView`, using the shared
`43.75rem` threshold; Search does not hide or resize the Inspector.

`e2e/ios-fullscreen.spec.ts` covers the fullscreen article with the iOS check answered as
iOS does. It does not run iOS, or verify real touch input or VoiceOver.

Browser coverage in `e2e/article-drawer.spec.ts` verifies article navigation,
reselection, history, threshold equality, root font scaling, column resizing,
drawer bounds, toolbar access, dismissal, focus return, and reader DOM identity.
`e2e/resizable-layout.spec.ts` verifies independent column bounds, keyboard
access, Search transitions, results and reading context, alignment, and dismissal.
Capture Search uses fixture title matches; browser checks do not verify native
IPC, embedding ranking, or native WebKit focus and pointer behavior.

## Article toolbar rows

The article toolbar is one row: Back and Forward, the address bar, and Search. The
address bar also holds the view selector and the article's buttons. When the toolbar is
narrower than `31rem`, `Toolbar.tsx` moves these to a capsule in a second row, as wide
as the toolbar: the selector at its start and the buttons at its end. Reload stays in the
address bar, because it acts on the address and the load progress shows there. In a
drawer of any width, they are instead at the end of the row that holds the window
buttons, before Close and without a capsule. `AppLayout` renders this row and provides
the place for them through `ReadingPaneContext`. The
selector shows its name or an icon by the width of what holds it, through the `address-bar` and `article-actions` container queries. In the address bar, it becomes an icon before the toolbar takes two rows. The
moved buttons are new elements, so an open menu or popover closes.
`e2e/toolbar-rows.spec.ts` checks each layout.

## Article context menu in the reading pane

A secondary click on blank space in the open article opens a menu of the toolbar's
actions at the pointer. `Toolbar.tsx` renders it from the same state and handlers as its
controls, so an item is absent when the toolbar does not offer its control and disabled
when that control is. **Article Details** is a checkbox item while the Inspector fits beside
the article, checked while it is shown. `EntityView` holds the menu (`useRowContextMenu`), and closing it
returns focus to the article.

Selected text, links, images, video, and audio keep the system's menu, which has actions
such as **Copy** and **Look Up**. WebKit selects the word under the pointer before the
`contextmenu` event, so a click on a word counts as selected text. The article's own script
decides which menu opens and sends the pointer's position to `HtmlReader`. The PDF viewer
keeps its system menu.

## Drag and drop

The main window sets `dragDropEnabled` to `false`. Tauri's own handler would otherwise
receive every drag, and the page would get no drop in Favorites. The web view then also
receives files and links dragged from other apps, which it would open in place of Xaga.
`ui_network::is_app_page` therefore limits the main window and its frames to Xaga's own
pages.

## Titlebar pointer access

The titlebar is the window's drag surface. It is as tall as a toolbar row: the
`--toolbar-inset-top` inset, a control of `--toolbar-control-size`, and the `0.5rem` below it.
Application columns overlap it through the app's negative top margin. It uses
stacking level 2 to receive pointer input above the positioned columns and
inline article modal, so every control in that row must sit above it: toolbar,
header, and Sidebar controls and column resize handles retain higher stacking
levels. Inline Search's frame also sits above the titlebar, so its input row
handles dragging itself. Modal drawers and their backdrops remain above the
titlebar. `useWindowDrag` gives blank areas native dragging on primary mouse
down and native maximize toggling on double click. Buttons, links, and fields
retain their own pointer behavior. `TitleBar.test.tsx` checks these native API
requests and their exclusions.

`e2e/titlebar-controls.spec.ts` checks pointer access to the top-row controls and
over each column at wide and narrow widths and at default and enlarged root text
sizes. Browser checks establish hit targets; actual macOS movement and maximize
behavior require native verification.

## Window buttons in full screen

macOS full screen normally slides the titlebar over the page to show the window
buttons, covering the toolbar row. On entering it,
`src-tauri/src/desktop/full_screen.rs` hides that bar, makes it ignore the pointer, and
adds system-made window buttons to the main window, at the top left of the
space the page reserves for them. They fade in under the pointer, without
animation when reduced motion is on. Close goes through Tauri so that shutdown
runs, minimize is disabled, and zoom leaves full screen. Leaving restores the
bar and removes the added buttons.

While the added buttons are in the window, `standardWindowButton` returns the added
minimize and zoom buttons, but still returns the window's own close button. `wry` and
`tao` use it to apply `trafficLightPosition` when the content view draws and when the
title changes, so they move the added buttons too. `full_screen.rs` observes the frame
of each added button and puts them back whenever one moves.
`src-tauri/tests/full_screen_buttons.rs` checks their positions.

Creating the buttons and reaching the bar through the close button use public
AppKit API. The bar's structure and the `_mouseInGroup:` method that draws the
button symbols are not documented by Apple, so a macOS update can change this
behavior. Native verification is required: browser tests cannot reach it.
