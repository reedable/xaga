# Browser integration tests

The Playwright suite runs the actual React UI against the
[browser capture platform](browser_capture.md), using its existing fixtures,
reset operation, and readiness marker. It requires no Rust build, personal
library, or external network responses during the tests.

Follow the [UI and UX testing convention](../conventions/testing/ui_testing.md) when
changing user-facing behavior or interaction.

## Run locally

From the Xaga directory:

```sh
npm ci
npx playwright install chromium
npm run test:browser
```

`npm test` includes this suite along with script, UI, Rust, and native GUI tests.
`npm run test:ci` runs browser tests first, followed by the headless script, UI,
and Rust tests. The native GUI suite is separate.

On Linux, install the browser's operating-system dependencies as well:

```sh
npx playwright install --with-deps chromium
```

Dependency and browser installation require network access. Test interactions
allow only the local application origin and embedded resource bytes. Unexpected
external requests are blocked and fail the test; unhandled browser errors also
fail it. Browser console warnings and errors are retained in failure diagnostics.

Playwright starts `npm run ui:capture -- --port 1421`, waits for the server, and
stops it after the run. Port 1421 must be free. The runner refuses to reuse an
existing server so an unrelated app or native development server cannot silently
supply the test UI. Startup failure fails the command.

Each test receives a fresh browser context and page, starts a fresh in-memory
mock dataset, and uses `waitForCaptureReady` to wait for `html[data-capture-ready="true"]`.
Initial startup and reset use the test's existing total time budget, including
capture module loading, provider initialization, fonts, and the first rendering
frame. They do not use the five-second behavior-assertion deadline. A startup that
never reaches the marker still fails at the test deadline; no retries or fixed
startup sleeps are used. `e2e/capture-startup.spec.ts` holds the capture module
request through an ordinary assertion's deadline, then releases it and requires
startup to finish. The test rejects the previous short startup assertion.
Later steps wait
for visible UI results, including article headings, counts, highlights, and
collection membership. Tests do not use fixed delays. Viewport, locale, timezone,
color scheme, and motion preference are fixed in `playwright.config.ts`.

Every test starts at the same date and time, `testStart` in `e2e/fixtures.ts`, so its result
does not depend on the day it runs. The shared `test` shifts the date in every page of the
context, and time then passes normally. Timers and animation frames stay real. Import `test`
from `./fixtures`, not from Playwright. A test that needs another date or must control
timers calls `page.clock.install` with an explicit `time`; without one, Playwright uses the
real date. In test code, read the time from the page rather than from Node.
`e2e/test-date.spec.ts` checks the date.

Run one workflow or check repeated isolation with:

```sh
npm run test:browser -- --grep "Topic matches"
npm run test:browser -- --repeat-each=2
```

The suite runs Chromium with two workers locally. CI splits it into four shards of one worker each, with no automatic retries. Update the
installed browser with `npx playwright install chromium` after upgrading the
locked Playwright dependency. `npm run typecheck` includes the browser tests and
runner configuration.

Local runs continue after a failed case by default. To stop after the first
failure, run `npm run test:browser -- --max-failures=1`.

## Coverage

`e2e/article-drawer.spec.ts` checks narrow and wide navigation, Entry reselection,
annotation/favorite/URL activation, history, responsive boundaries and font
scaling, column resizing, toolbar access, nested dismissal, virtualized focus
return, and retained reader DOM, document, scroll, and Find state. The native
`cargo test -p xaga --test main_window_layout --locked` fixture checks Cocoa's
main-window constraints and resizing at 320 × 256 logical pixels. It uses a blank
webview without account settings or user libraries. Browser tests do not verify
native WebKit focus or pointer behavior.

`e2e/reader-overflow.spec.ts` uses the `reader-overflow` capture scenario's full
Related list with wrapped titles. It verifies that the reading pane stays inside
the window in inline and drawer presentations, that related results scroll
without moving the outer page, and that the toolbar and column headers remain
within the viewport. The default capture scenario has no related results.

`e2e/resizable-layout.spec.ts` verifies independent column resizing and bounds,
keyboard separators, Sidebar thresholds, exact inline/drawer Search boundaries,
root font scaling, live dragging, retained Search results and reading context,
reader alignment, focus restoration, and Escape/backdrop dismissal. The Search
slide check pauses the production CSS width transition and samples its start,
intermediate progress, and end while holding MUI's completion timer. It verifies
motion and retained layout without requiring a runner to deliver intermediate
frames within a wall-clock recording window.

`e2e/workflows.spec.ts` exercises:

- Keeping All Items available across section changes and unmatched collection
  filters entered through the filter panel, with keyboard navigation and
  selected-state feedback.
- Opening an article, changing read status, and checking Unread membership and
  aggregate/feed counts after the providers update.
- Choosing and changing a bookmark color, verifying accessible labels and article
  text alignment, revisiting the article in Saved, and deleting the bookmark.
  The workflow compares the article button’s accessibility tree before assignment,
  after recoloring, and after removal without prescribing announcement wording.
  Component tests check distinct label text for all six colors; browser coverage
  verifies that the output reaches the accessibility tree.
- Selecting a passage with a real browser click, adding a colored annotation and
  comment, and revisiting its highlighted passage through Saved.
- Browsing Topic matches through the collection
  selector when the responsive layout hides the sidebar.
- Adding an article to Favorites and removing it while preserving the reading context, followed
  by arrow-key navigation through the open list.
- Resetting after edits and restoring the initial dataset, navigation, filters,
  and sidebar expansion.

`e2e/settings.spec.ts` opens Settings through the capture platform’s `window=settings`
parameter and existing readiness/reset mechanism. It checks General/Appearance/
Privacy/Security organization, secure defaults, exact large-integer transport,
redirect validation, successful saving across panel navigation, and refusal/retry.
Component tests cover coordinated close, in-flight saves, invalid input, and
failed drafts; backend tests cover persisted changes and live runtime handles.
The browser mock does not verify native window closing, native IPC, disk writes,
or actual network-policy enforcement.

`e2e/bookmark-colors.spec.ts` checks all six article bookmark borders in light
and dark themes with selection, unread, hover, and keyboard-focus cues. It attaches
row screenshots for visual review. The capture startup helper accepts a theme
through the existing capture URL parameter.

`e2e/list-byline-overflow.spec.ts` checks that a ListView row puts the site on a line
below the date when the list is 20rem or narrower, and keeps both on one line when it is
wider, in the live and the restored list. Text too long for its line gets an ellipsis. It
also checks that the unread dot is level with the date, that **In Trash** stays whole
beside them, and that the accessible name keeps the whole text. It replaces the text in the
page, because the fixtures' sites are short.

`e2e/article-load-progress.spec.ts` uses the `article-load` scenario, which holds each
page load until the test dispatches `capture:finish-article-load`. It checks that the
bar stays inside the address bar and moves nothing in wide and narrow panes and both
themes, that it appears for each kind of load and not for a saved article, that it
stays with its article, and that it follows the motion preference. Component tests
cover its timing, failure, and cancellation. The browser mock does not verify
native page loads.

`e2e/toolbar-rows.spec.ts` checks where the article view selector and the article's
buttons are: inside the address bar, in a second row in a narrow pane, and beside the
window buttons in a drawer down to 320 pixels. It checks that they clear the reserved
window-button space, that Reload stays with the address, that an open menu closes when
its button moves, and that Restore takes their place in Trash.

`e2e/reader-context-menu.spec.ts` right-clicks blank space in an open article. It checks the
menu's position and items, going back, the view, read status, the bookmark popover, the Inspector, Trash,
a read-only library, and focus return. It also checks that selected text, links, and images
keep the system's menu. The browser cannot show the macOS menus.

`e2e/focus-rings.spec.ts` moves focus by keyboard to a Sidebar section header, a
chosen tag in the library filter, and an article's tags, and checks that each draws
the focus ring. It covers both themes in the Sidebar, checks that a click draws no
ring, and attaches screenshots.

`e2e/reader-theme.spec.ts` checks that an explicit Light or Dark setting gives the
article the same colors under either system appearance, that its background
matches the surrounding panes, and that increased contrast keeps lliwio's black
background in the dark theme.

`e2e/palette.spec.ts` checks that the Appearance setting turns Xaga's palette layer
off and on.

`e2e/annotation-routing.spec.ts` exercises recoloring and deleting selected
annotations in article, All Items, and Topic lists, and editing an unselected
annotation while browsing a Feed. It checks selection and retained reading/list
context. Component tests cover selected annotation routes in all four contexts,
history replacement, and late events; Feed lists expose article items in the UI. The complete
creation, browsing, recoloring, and removal workflows have a 60-second total test
budget; individual assertion deadlines and the suite's no-retry policy remain
unchanged.

`e2e/reading-history.spec.ts` checks opt-in recording, visit order, and
clearing, and resumes Back and Forward in fresh windows. It checks that a History
Collection keeps an article in Trash under All, and that Unread, Saved, and the
library filter leave it out. The resume workflow
loads four pages and has a 60-second total test budget; individual assertion
deadlines and the suite's no-retry policy remain unchanged.

`e2e/article-view-history.spec.ts` checks that Back and Forward restore each
article's view with recording on and off, including in a fresh window, and that an
older destination without a view uses the default. It also checks that a History
Collection opens each article in the view of its visit, that switching views records
another visit, and that switching views there records none. With the `missing-body` capture
scenarios it checks that Reader downloads and shows a missing body after a
switch, after Back, in Trash, in a read-only library, and from the restored
list. With `slow-authors` it checks that Back and Forward show each article before
its author names arrive. The mock does not verify native page loading or saved
history files.

`e2e/filter-history.spec.ts` checks Topic/article Back and Forward after filter
changes and read-status updates. It verifies that filters do not add history
entries, that the current filter survives history and collection navigation, and
that a restored article can remain open while excluded from the Unread list.
It also checks history-only scrolling with retained focus, and unchanged list
scroll position after clicking an entity and rendering its article.
Collection browsing is checked against the complete browser history state:
switching collections leaves it unchanged, and Back/Forward restores the
collection captured when each article was opened, even after intervening browsing.

`e2e/topic-sort.spec.ts` checks the Topic sort button and its menu with the Sidebar
shown and hidden: pointer and keyboard use, focus return, the disabled choice while
ranking initializes, and the header layout at the minimum list width and with
enlarged root text.

`e2e/sidebar-height.spec.ts` checks the measured height threshold, equality,
font scaling, live resizing and focus transfer, compact selection through the
shared list state, the all-collapsed default, creation actions,
empty filtered lists, read-only browsing, and scroll access in long lists and
five- and 24-level group fixtures. Screenshots cover both themes. The opt-in
`sidebar-height` capture scenario owns the extra fixture data; it does not alter
the default dataset. Sticky group geometry and organization are covered separately below.

`e2e/sidebar-progress.spec.ts` checks that preparing Text Search, each stage of the model
download, and an index rebuild show at the bottom of the Sidebar, that the lists take the
space back, and that the status fits with enlarged text and at the minimum window height.
It also checks that a missing model and a failed download stay notifications.

`e2e/window-buttons-corner.spec.ts` looks for any control, icon, or text in the space
reserved for the window buttons, without naming one, at startup and in the ordinary window,
with the Sidebar shown, hidden, and showing the read-only lock. The browser does not draw
the window buttons themselves.

`e2e/startup-view.spec.ts` checks that the live list replaces the restored one by itself,
that the rows in view stay in place, also when the first of them has left the list, and
that the open article stays open.

`e2e/sidebar-controls.spec.ts` covers the filter panel in both
themes, that the panel does not take focus at launch and that Escape keeps it, Tab
navigation, clearing, selecting a collection, hiding the sidebar, header match counts, name highlighting, and short windows with root
text scaling. The suite also checks that Unread combines with the
name filter, prunes nested favorites, responds to read-status changes, and retains the
open Topic and reader, and that Saved and Unread replace each other. The document
indexing workflow verifies that disabling indexing keeps the choice, removes counts,
and hides no Feed. Read-only workflows verify that filtering remains usable without
library write access.

`e2e/sidebar-virtualization.spec.ts` checks that long flat collection lists mount
only a subset of rows, reach the last row by scrolling, retain selection, and
handle filtering from the bottom through matching, empty, and restored results.
It covers tall/compact resizing, root text scaling, both themes, and forward and
reverse Tab traversal across virtual rows without trapping focus at the boundaries.
The existing `sidebar-height` fixture supplies the long list. Component tests use
a layout-free Virtuoso mock for row interactions; browser tests exercise the real
virtualizer. Favorites remains a nonvirtual nested tree, covered by the sticky
group and height suites.

`e2e/sidebar-rearrangement.spec.ts` checks that rows glide when a virtual list changes and
when a Favorites folder is renamed, that scrolling moves nothing, and that rows move at once
with reduced motion.

`e2e/sidebar-filter.spec.ts` checks keyboard entry to the filter panel and arrow-key selection. It checks that each choice filters, counts, and orders collections and
items together, and that a count equals the number of rows that opening the collection
lists, for All Items, Feeds, Tags, and History, and that History has no count under
Unread. It also covers a restored filter,
reading from an Unread History list, and synchronization with the View menu, with the
sidebar shown and hidden. The capture platform stands in for the menu through
`xagaCapture.selectCollectionFilterMenu` and `getCollectionFilterMenu`; the shared
`selectFilterFromMenu` and `expectFilter` helpers use them. Provider tests cover
menu events and failed menu updates. Projection tests cover nested groups and count
updates. The native `collection_filter_menu` test verifies macOS menu construction,
checkmark updates, enabled commands, and Cocoa action dispatch.

`e2e/collection-edit-button.spec.ts` hides the Sidebar and uses the Edit button to
rename, merge, delete, and set the Favorite destination of a Tag, to move and
delete a Smart Folder, and to add and remove a History Collection in Favorites.
The capture platform's `renameTag` refuses a name another Tag has, as the native
rename does.

`e2e/article-context-menu.spec.ts` opens an article's context menu by pointer and
keyboard and performs each item without opening the article. It covers a partial
save failure, annotations, Trash, a read-only library, and indexing off. It also
marks the articles above a date heading and checks that the first has no menu. Under Unread it checks that marked articles show that they are read and then
leave, that the next article stays in view with the focus, and that the outline marks
only the row whose menu is open.

`e2e/inspector-system-menu.spec.ts` right-clicks blank space, a tab, and a Topic in the
Inspector's panel, and blank space in its drawer, and checks that the app prevents the
system menu. It also checks that the tag field, selected text, and the field of a tag's
dialog keep that menu, and that a tag opens Xaga's. Chromium does not show what the
macOS menu contains.

`e2e/inspector-toggle.spec.ts` shows and hides the Inspector from the toolbar beside the
article, in a narrow pane, and in Trash. It checks that the choice lasts across articles,
window sizes, and a reload, that focus stays in place, and that annotation details still use
the drawer. It records each width of the article while the panel or Search moves, to check
that the article is laid out once. The capture platform keeps the setting in `localStorage`.

`e2e/sidebar-stability.spec.ts` checks that a count change updates the number and moves,
hides, or adds no row until the filter changes, and that an open list of every kind of
Collection keeps a read article after a Feed refresh and an index notification. It checks
that selecting a Collection, with and without the library filter, or opening a Favorites
folder moves nothing in its row, and, on macOS only, that a selected name is heavier.

`e2e/list-row-stability.spec.ts` checks, at every list width, that selecting an article
changes neither the height of its row nor the place of any word in its title. It also
checks that the selected title is heavier in both themes. That check needs the macOS
system font, so it is skipped on other systems, including CI.

`e2e/list-first-row-space.spec.ts` checks the space above the first row of a list without
date headings, live and restored, that it scrolls away with the rows, and that a list with
date headings has none.

`e2e/collection-mark-all-read.spec.ts` marks Collections as read from their Sidebar
menus without opening them. It covers the Saved and library filters, a partial save
failure, a read-only library, and indexing off.

`e2e/library-filter.spec.ts` sets the library filter to a tag and to a word, and
checks the Collections that remain, their numbers, the list each opens, and
removing a tag from the keyboard. It also checks the tag menu, the words that stay
when a tag is chosen, **Clear Tags**, and that the list footer does not move during a
match.

Assertions use visible controls and results through roles and stable control
identities. Field names, selected state, counts and saved fixture data establish
behavior; tests do not depend on English UI labels or explanatory copy. The capture API is used only to
exercise its reset operation; tests do not modify mock data directly. The dataset
and its behavior remain owned by the capture platform.

This suite establishes UI integration with the in-memory platform. Native IPC,
filesystem persistence, backend correctness, and native-only workflows require
the existing component, Rust, and GUI checks. Each suite can also be run individually. Screenshot baseline testing is outside this suite's coverage.

`e2e/titlebar-controls.spec.ts` verifies that the responsive collection refresh
control sits to the right of the reserved macOS traffic-light space, remains
within its list column, and accepts focus and clicks at narrow widths. It also
checks the disabled read-only control's tooltip. Browser measurements cover the
reserved space; actual native window-button geometry requires a separate macOS
check.

`e2e/smart-folders.spec.ts` covers Smart Folder creation, opening at All,
criteria edits, removal, the Tag deletion warning and the folder's updated
criteria, and Back past a deleted folder. The capture platform does not verify
native persistence or the creation journal.

`e2e/folder-menu-smart-folder.spec.ts` creates Smart Folders from the menus of a top-level, a
nested, and a collapsed folder, and checks that each is in that folder and that canceling
leaves nothing behind. Component tests cover a Smart Folder that cannot be created or moved.

`e2e/dialog-initial-focus.spec.ts` checks that the dialogs for folders, Smart Folders, Topics,
Feeds, Tags, and favorites open with their first field focused, from the add menu, the context
menus, and Share, and that closing a folder dialog returns focus to the folder's row.

`e2e/favorite-folder-collection.spec.ts` opens folders in Favorites from their names, counts, and
the header's selector, and expands them from their chevrons. It checks that each article is listed
and counted once under every filter, **Mark All as Read**, a read-only library, keyboard order,
changes to the open folder, Back and Forward, and a restored startup view. The Rust tests in
`crates/xaga-core/src/query/folders/tests.rs` cover the query for every kind of favorite.

## Dragging favorites

`e2e/favorite-drop-target.spec.ts` checks which area is marked while a row is dragged
over groups, nested groups, the Favorites header, and outside the list, that a group
is no target for itself, and that a row can be dragged to the top level in the tall and
compact layouts when only groups are there. The capture platform does not run Tauri's
native drag handler. `src-tauri/tests/main_window_layout.rs` checks that the main window
turns it off; an actual drag requires a native check.

## Sticky group headings

`e2e/favorite-sticky.spec.ts` covers nested sticky geometry and release at sibling
and root boundaries, single-line truncated labels after renaming, font scaling, column resizing, layout
resizing, the outermost-five-level cap, both motion preferences, temporary filter
expansion, keyboard traversal, count accessibility, actions, group creation,
renaming, moving, drag and drop, removal with child promotion, and read-only use.
The `sidebar-sticky` capture scenario owns the grouped data; the same fixture can
be selected with `fixture=favorite-groups` alongside a read-only scenario.
Capture group edits validate and commit the in-memory tree atomically; they do
not establish native IPC, file persistence, or core validation correctness.

The fixed-cap short-window screenshot records a known limitation, not an
accessibility pass: enough sticky headings can cover the list viewport. To see
it interactively, start the capture server, open `/?scenario=sidebar-sticky`, set
the browser viewport height to `15rem` at the default root font size, and scroll within the
Five branch until its favorites reach the top. The test attaches heading
measurements and `fixed-cap-short-window.png`. No adaptive overflow policy is
implemented. Native WebKit rendering and focus require separate checks.

## Failures and CI

The shared **Browser tests** job runs for pull request verification,
**Release Candidate**, and **Release**. It runs on Linux after **Source checks** pass, in parallel with
**Script and UI unit tests**. A four-way matrix (**Browser tests (1/4)** through
**(4/4)**) splits the suite with Playwright's `--shard`, so each shard has its
own runner. After checkout and dependency installation, each shard installs
Chromium and runs
`npm run test:browser -- --max-failures=1 --shard=<n>/4` with a 30-minute limit,
so it stops after its first failed case. Other shards keep running.

Use **Re-run failed jobs** to retry the failed shards in the original Xaga run.
A failed browser shard blocks PR verification and release packaging. Each shard
uploads `playwright-report/` and `test-results/` as the
`browser-integration-<attempt>-shard-<n>` artifact, retained for 14 days,
including when browser tests fail.

For a failed browser test, `test-results/` contains screenshots, a trace, browser
console/error/request diagnostics in `browser-log.json`, and Playwright's error
context. The HTML report links these artifacts:

```sh
npx playwright show-report
npx playwright show-trace test-results/<failed-test>/trace.zip
```

Inspect the failing assertion and error context first, then the browser log and
trace for the preceding interactions. Startup failures appear in the command or
CI step output; they may occur before a browser can produce artifacts. Reports
and test results are ignored by Git and replaced on subsequent runs, so copy any
diagnostics you need before rerunning.

## Native feed-refresh notification

`npm run test:gui` runs this check in both of its modes. To run it alone on macOS with a
desktop session, start Vite in one terminal:

```sh
npm run ui:dev -- --host 127.0.0.1 --port 1422
```

Then run:

```sh
cargo test -p xaga --test feed_refresh_webview --locked
```

This fixture uses the production native refresh command, IPC adapter, feed hook,
and shared notification component together. A temporary library and controlled
proxy supply one successful feed and one HTTP 403 failure. It checks the visible
failure message, cleared loading, retry, and persistence of the successful feed.
To verify the Feed article-view preference through the same native window
without waiting for a visible notification, run the fixture in settings mode:

```sh
XAGA_TEST_FEED_SETTINGS_ONLY=1 cargo test -p xaga --test feed_refresh_webview --locked
```

This mode saves and clears the preference using the production settings command
and checks the refresh response and the preference read from the saved Feed.
It does not read or modify account settings or user libraries. The fixture page
is test infrastructure and is not an application entry point.

`e2e/annotation-tags.spec.ts` covers annotation tag assignment by keyboard,
creation with immediate assignment, recoloring, passage browsing with retained
tag selection, and read-only assignment display and focus return in a narrow
drawer. These fixtures do not verify native IPC, library locks, Markdown writes,
registry transitions, or upgrades; Rust and platform tests cover those boundaries.

`e2e/read-only-lock.spec.ts` checks that the read-only lock stays between the space
reserved for the window buttons and the add button at two root font sizes, has a
name and a tooltip, and opens the explanation with the pointer and keyboard. The
real window buttons, in a window and in full screen, need a native check.

`e2e/library-upgrade.spec.ts` covers the read-only lock in both themes,
automatic startup explanation and reopening, model-independent upgrade,
read-only continuation, progress polling recovery, failure/retry, restart failure,
unknown counts and memberships, backup failure and retry, unsupported or unknown
versions, interrupted upgrades, and lock-only status.
Screenshots attached to confirmation tests support visual review. The capture
platform owns these scenarios; no personal library is converted. Native browser
opening, process spawning and disk locks require platform and Rust checks.

Feed-refresh failures use a persistent summary with a scrollable details dialog.
The component test advances timers to verify persistence until dismissal; browser
coverage checks fourteen failure rows, scrolling, both themes, dismissal and retry.
The native feed-refresh fixture opens the production details dialog through the
real refresh command and verifies the failing feed separately from saved successes.

`e2e/article-comment.spec.ts` covers saving and clearing comments,
separate article and passage targets, keyboard dismissal, and read-only
pop-ups. `e2e/marking-colors.spec.ts` covers list updates and passage
recoloring while preserving the reading document, selection, and comment.
`e2e/pdf-bookmarks.spec.ts` covers the same article toolbar controls for
stored PDFs, including refused bookmark writes. Component tests cover
refused comment writes and navigation during a save. The native
`stored_pdf_comment_survives_bookmark_changes_and_read_only_access` test uses
Tauri’s command handlers and a real PDF companion to check persistence and
read-only access.

`e2e/list-view-header.spec.ts` checks that the ListView header has no
**Filter items** input and that keyboard focus moves from **Refresh library** to the
collection selector. It also checks that **Filter library** still narrows the
list. Component checks cover the control's absence with indexing on and off and in
an article's list, and superseded collection queries. Browser tests do not
establish native IPC or LanceDB query correctness.

`e2e/sidebar-toggle.spec.ts` checks the Sidebar toggle in both button groups:
its position after Refresh, the pressed state, keyboard operation with focus
handed to the other toggle, the View menu event path, and the collection Edit
button beside it. Browser tests do not verify the native menu checkmark.

`e2e/trash.spec.ts` checks that the inline Inspector shows Related and read-only
tag assignments in Trash and that the narrow layout keeps the article details button. It also empties Trash from the Trash row's menu.

## Error Console

`e2e/error-console.spec.ts` uses the existing capture platform to open retained
errors through the toast, revisit per-Feed Details, preserve the full-batch toast
action, close and reopen history, group repeats, select the referenced group,
and clear history after a session reset. Both themes have attached screenshots.
Capture uses a dialog to represent the separate native window without replacing
the underlying application. `cargo test -p xaga --test error_console_window --locked`
verifies the production native menu/window lifecycle and real history IPC against
an isolated blank local page. Native retention tests establish the count and byte
limits; browser fixtures do not establish native memory bounds.
