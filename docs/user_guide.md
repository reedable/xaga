# Xaga User Guide

Use Xaga to follow feeds, read articles, and keep passages and ideas you want to
return to. This guide walks through those everyday tasks.

## Open your library

Follow the [installation instructions](installation.md), then choose **File →
Open Library** to select your library folder. See the
[library upgrade instructions](library_upgrade.md) when preparing a new folder
or opening a library from an older version. Opening a folder does not upgrade it.

Xaga refuses to open libraries at version 0.17 or earlier or libraries whose
version it cannot determine. The startup dialog offers **Quit**. For supported
libraries, **Continue Read-Only** is available when applicable. A red
lock at the top of the sidebar shows that the library is read-only. Click it to
reopen the explanation.

Close other Xaga windows using the library before upgrading. Choose
**Backup and Upgrade** to save a compressed archive beside the library folder
before conversion. The archive excludes index files. If you already made a
backup, you can choose **Upgrade**. Restore the backup to undo an upgrade.
Keep Xaga open while it reports progress. After success, it restarts and checks
write access again.

For a newer library or upgrade target, **Upgrade Xaga** opens the releases page.

If another process was using your library when you opened it, close that
process and return to the Xaga window. Xaga checks again and enables changes
when it can, so you can keep browsing. With document indexing on, this also
requires the search model. Xaga also becomes read-only if it can no longer
confirm its write access. Changes that had not been saved report an error. See the [upgrade guide](library_upgrade.md) for recovery.

The examples below use a small fictional library: **Field notes** is a feed,
**A garden for every season** and **Following the water** are articles, and
**Everyday discoveries** is a Topic.

While the search model and the library index get ready, the bottom of the sidebar shows
what Xaga is doing, such as **Preparing Text Search…** or **Updating…**. When **Keep main
window state between launches** is enabled, Xaga opens with the list you last had open,
and you can read its articles while search is still getting ready. If the list has
changed since then, **Update** appears in the sidebar, or in the list if the sidebar is
hidden or shows the lock. Select it when you’re ready to see the latest rows. If Xaga
can’t check the list, use **Retry** above it.

## Download the search model

On a launch with no complete model installed, Xaga asks whether to download it,
unless **Settings → General → Ask to download the search model at launch** is off.
Choose **Download** to get the approximately 91 MB model from Hugging Face.
The model runs on your Mac. Hugging Face sees your IP address and when you
attempt the download.

Choose **Turn Off Indexing** to decline for this library. In a read-only
session, **Not Now** dismisses the prompt for the session and keeps the saved
preference. To offer the download again, turn on **Index documents** in
**Settings → General**. Text Search becomes available after installation and
initialization succeed. If this library already has an index, its lists, counts,
Sites, Tags, related items, and Topics work without the model. Changes you save
reach the index after the model is installed. During setup, the bottom of the
sidebar shows download bytes when available, then verification and installation. If setup fails, open
**Details** for the reported error. **Download Diagnostics** opens the recent
download record when one is available. A download failure or account-lock conflict
leaves **Retry** available; retrying asks for confirmation again.

If Xaga reports a model checksum failure, follow the message before reopening.
If the damaged file was deleted, the next launch offers the ordinary download
choice.

## Index documents

**Settings → General → Index documents** controls whether Xaga indexes the open
library. Indexing is on by default, uses computation, and makes browsing faster.
You can change the setting with or without the search model installed.

With indexing off, you can browse saved articles in **All Items**, **Imported**, Feeds,
**Trash**, and **History** when enabled. You can also use the list's text **Filter**. Xaga reads saved files directly, which can take
longer. Text Search, Topics, Sites, Tags, Favorites, the Inspector, and unread
counts are unavailable. If your current view is unavailable, Xaga opens
**All Items**. Ordinary library changes still save. Xaga keeps the saved data and
reconciles its index from the library when you turn indexing back on.

### When the index isn't ready

Lists, counts, Topics, Sites, Tags, Smart Folders, Text Search, and related items use the
index. If the index can't supply them, Xaga says why:

| Message                                             | What it means                                                       | What to do                                                                                                          |
| --------------------------------------------------- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| **Preparing the library index…**                    | Xaga is opening or replacing the index.                             | Wait. The list loads when the index is ready.                                                                       |
| **This library has no index**                       | Xaga has not built an index for this library.                       | Follow the message: [download the search model](#download-the-search-model), or open the library with write access. |
| **Xaga hasn’t finished building the library index** | You see what is available so far. Some items may be missing.        | Wait for the build to finish. If it doesn't finish after a restart, [rebuild the index](#rebuild-the-index).        |
| **The library index is unavailable**                | Xaga couldn't open the index. Your saved articles are not affected. | Restart Xaga. If that doesn't help, [rebuild the index](#rebuild-the-index).                                        |
| **Xaga couldn’t load this list**, or other results  | Xaga couldn’t read the index. Results that were already shown stay. | Choose **Retry**.                                                                                                   |

Feeds and Topics stay in the sidebar without counts while their counts are unknown. You
can still open **Trash**, **History**, and articles that you find there or in **Favorites**.
Filtering by Tag needs the index. Words in **Filter library** then filter only the open list.

If only the search model is missing or couldn't start, Text Search is unavailable, but
lists, counts, and related items still work.

### Rebuild the index

The index is a copy of what your library files contain, arranged for fast lists,
counts, and search. Rebuild it if:

- Xaga says that the library index is unavailable or that it couldn’t start the search
  model, and restarting does not help.
- Lists, counts, Topics, or search results are wrong or missing saved articles.

Choose **Settings → General → Rebuild Index…**. Xaga first says about how long the
rebuild takes for your library. Choose **Rebuild Index** to start, or **Cancel** to
keep the existing index. Xaga then deletes the index and builds a new one in two
stages:

1. Xaga adds your saved items. Until this finishes, lists, counts, Topics, Sites,
   Tags, and Favorites are empty or incomplete, and you can't rename a Tag.
2. Xaga prepares search. Until this finishes, Text Search, related items, and
   Topics are incomplete. This stage takes much longer.

A rebuild does not change your articles, Feeds, Topics, Tags, Favorites, annotations,
images, PDFs, or reading history. You can keep reading and saving. The new index
includes the changes you save.

**Settings → General** shows how much is done. The bottom of the sidebar also shows the
first stage. If you quit Xaga, it completes the index
the next time you open the library with write access, and shows its progress again. If
the rebuild fails, choose **Rebuild Index…** again. The first time Xaga indexes a library,
it shows the same progress.

You can't rebuild the index of a read-only library, while **Index documents** is off,
or without the search model.

## Add a feed

1. Click **New**, the **+** at the top of the sidebar, and choose **New Feed…**. With the
   sidebar hidden, **New** is above the article list.
2. Enter the feed's address in **URL**. Use the RSS or Atom feed address supplied
   by the website. The address must start with `http://` or `https://`. Xaga changes
   `http://` to `https://`, so it can't add a feed that is available only over HTTP.
3. Optionally enter a **Name**. To keep a favorite, choose **Top Level**
   or a folder in **Favorite destination**.
4. Click **Add**, then select the feed to browse its articles.

To see the description a feed's publisher supplies, right-click the feed in the
sidebar and choose **Edit Feed…**. You can select and copy the text under
**Description**, but not edit it. Xaga updates it when the feed refreshes, and
omits it when the publisher supplies none. Search also uses it to find feeds by
meaning.

If feeds fail to refresh, a notification shows the number of failures. Choose
**Details** to read each feed’s name and failure reason. The list scrolls, and the
notification stays until you dismiss it. Use **Refresh library** to try again.

To delete a feed, choose **Edit Feed…**, then **Delete Feed…**. Its articles stay in your
library, but its list of items is deleted. If you add the feed again, the list has only
the items its publisher still offers.

## Revisit an error

Choose **View → Error Console**, or **Open Error Console** in a notification,
to revisit errors from this Xaga session. The console shows the affected target
when known, repeat count, and first and last occurrence times. **Details** opens
the available loading diagnostics or Feed failure information. Diagnostics can
expire before their error summary; the dialog reports when they are unavailable.
**Copy Diagnostics**, where available, copies technical information for review.

Closing the console keeps its history. Quitting Xaga clears it. History is
limited to 500 groups and 5 MiB, so older groups can disappear as new errors arrive.

## Find and read an article

Choose a feed, or choose **All Items** at the top of the sidebar to browse across
your library. To show only what you have not read, choose
[**Unread**](#filter-collections-and-items) at the top of the sidebar. Then click an article to open it in the reading
pane.

To narrow a list by tag or words, use [**Filter library**](#filter-the-library-by-tag-or-words).
To read everything with one or more tags, choose them under Tags. Tags belong
directly to each article or annotation; an article’s tags do not include its
annotations, or vice versa.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/reading-dark.png">
  <img src="images/user-guide/reading.png" alt="Xaga with All Items on the left and A garden for every season open in the reading pane.">
</picture>

In Reader, the reading pane shows an estimated reading time above the article
text. Xaga estimates 200 words per minute and rounds up to the next whole
minute. The estimate appears when the article has readable body text. Summary
view omits it.

Both Summary and Reader show a byline beneath the title when the publisher
stated an author, a publication date, or both. Xaga shows the publisher's
publication date, not the update date used to order lists, and omits a missing
or invalid field. It reads authors from the saved Feed, so the byline works
offline. An article saved directly from a webpage shows its date when it has one.

Opening an article marks it as read. To change that status, open **Share** in the
reading pane's toolbar and choose **Mark as Unread** or **Mark as Read**. With **Unread** chosen, the
counts beside collections update. An article can stay in the open list
until you change views or filters, so reading does not make your place disappear.

You can also change an article without opening it. Right-click it in the list,
Control-click it, or focus it and press the Menu key or **Shift+F10**. Choose **Mark
as Read** or **Mark as Unread** to change its status. Choose **Mark This and Above as
Read** when you have caught up to an article: it marks that article and every
article above it in the list, including those you have scrolled past. In a list
grouped by date, right-click a date and choose **Mark Above as Read** to mark
everything above that date. The first date has nothing above it, so it has no menu.

Click **Article details** (ⓘ) in the toolbar to show or hide the Inspector beside the
article. Xaga remembers your choice for other articles and the next time you open it. When
the reading pane is too narrow for both, the button opens the Inspector over the window
instead.

In the reading pane, right-click or Control-click blank space in an article to open a menu
of the toolbar's actions, such as **Reload This Page**, **Summary**, **Reader**, **Open in
Default Browser**, **Article Details**, and **Move to Trash**. Selected text, links, and images keep the macOS
menu, with actions such as **Copy** and **Look Up**.

With **Unread** chosen, **Mark as Read** and **Mark This and Above as Read** in an
article's menu also take the articles they mark out of the list, after a moment.

To mark a whole collection, open it and choose **Mark All Read** below the list. To do it
without opening the collection, right-click it in the sidebar and choose **Mark All as
Read**. Both mark only the articles that the collection lists under your **All**,
**Unread**, or **Saved** choice and **Filter library**. Articles those hide stay unread.

If another editor changes an article or Topic file while Xaga is saving it,
Xaga keeps the other editor’s change and tells you the save was rejected. Xaga
tries to reload the affected open view so you can review the saved content
before trying again.

Lists ordered newest first group their rows under date headings. This covers
Feeds, Sites, All Items, Tags, Smart Folders, folders in **Favorites**, and Topics sorted by
**Most Recent**. A heading shows the local calendar day, with the year when it is not
the current year, and stays at the top of the list until the next day's heading
replaces it. Items without a usable date appear last under **Undated**. Sorting
a Topic by **Most Relevant** removes the headings, and sorting it by **Most
Recent** restores them. **History** Collections use the day you last
[visited each article](#revisit-articles-with-history), and **Imported** uses the day you
last imported it. Trash and an article's
own list have no headings. Screen readers announce each date heading in
reading order, and keyboard focus moves between items only.

Use **↑** and **↓** while an article in the list has keyboard focus to move
between articles, including across date headings. In a narrow window, use **Browse collections** above
the list to navigate when the sidebar is hidden.

## Revisit articles with History

In **Settings → General**, turn on **Record reading history** for the open
library. Open **History** in the sidebar to browse **Today**, **Last 7 Days**,
**Last 30 Days**, **YTD**, and prior years with visits. Articles are grouped
under **Today**, **Yesterday**, and then calendar dates, by when you last visited
them in that period. Each article still shows its own date. Opening an article from
one of these Collections keeps its previous visit time. It opens in the view you
last used on that visit, **Summary** or **Reader**. Switching views there does not
change the saved visit. Under **All**, an article you moved to Trash stays in History
with **In Trash** beside it until you empty Trash. Visits saved by Xaga 0.30 or earlier open in the article's
default view. With document indexing
on, open a Collection's context menu and choose **Add to Favorites…** to
keep it in Favorites. To remove it, choose **Move in Favorites…**, then
**Remove from Favorites**, and save. You can also choose the Collection's **Edit** button above the
list and set its **Favorite destination**.

Back and Forward resume from your saved position after you reopen the library. They
return to each article beside the Collection you opened it from, or beside **All Items**
if that Collection is gone.

On macOS, **History → Back** (**⌘[**) and **History → Forward** (**⌘]**) move
through the same history as the toolbar buttons in the main window. In an open
article loader window, they move through that window's page history and leave
the main window where it is. A command is dimmed when the focused window can't
move that way, including when Settings has focus.

Turn off **Record reading history** to pause recording and hide the History
Collections and favorites. Turn it back on to use the retained history again.

Use **Settings → General → Clear History…** to delete the library’s saved visits
and Back/Forward history while keeping the current view open. Your articles and their
read status stay, and you can’t undo it. **History → Clear Website Data…** deletes cookies and other website data, including
the data of every website in **Keep website sessions**. The websites stay in that
list, and your library and settings stay. You can’t undo it. Xaga relaunches to finish clearing. If some data remains, Xaga shows an error. Close any website windows and try
again.

## Delete or restore articles

Open an article and choose **Share → Move to Trash**. You can keep reading it
where it is. While the article is in Trash, you can view its content and
annotations and restore it before making edits. The toolbar then hides the
reload, share, and bookmark buttons. Restore the article to use
them again. In the Inspector, **Related** shows related
items, **Topics** shows similar Topics, and **Tags** shows the assigned tags with editing disabled.

Choose **Trash** in the sidebar to browse articles you've moved there. Open
one and choose **Restore**, beside **In Trash** to the right of the article view
menu, to return it to your library.
Choose **Empty Trash…** in the footer of the list, where **Mark All Read** appears
in other lists, and review the count before confirming permanent deletion of
the articles, their annotations, and their reading history. You can also right-click
**Trash** in the sidebar and choose **Empty Trash…**.

## Adjust the columns and Search

Select **Sidebar**, the last button in the group after **New** and **Refresh library**, to hide or show the sidebar. It does the
same as **Show Sidebar** in the **View** menu on macOS. With the sidebar hidden,
the group appears above the article list, at its right edge. The collection's own buttons, **Sort** for a Topic and **Edit** when it has one, are to the right of the group. The **Edit** button's tooltip
is the name of the form it opens, such as **Edit Topic…** or **Site Settings…**.

Drag the right edge of the sidebar or article list to change its width. Each
column resizes independently. Sidebar group labels stay on one line; widen the
sidebar to see more of a shortened label. The sidebar ranges from `15rem` to `22.5rem` and
the article list from `20rem` to `30rem`. To resize with the keyboard, Tab to the
edge, then use **←** and **→**. **Home** selects the minimum width and **End**
selects the maximum.

Choose **Search library…** in the reading pane toolbar to open search and search your library. When
there is room beside the article, Search appears inline. With less room, Search
opens in a drawer on the right. Resizing the window or columns preserves your
query, results, and open article. Press **Escape**, use the Search clear button,
or click outside the drawer to close it and continue reading.

Above the results, choose **Entries** for articles and annotations together,
**Topics**, or **Feeds**. Annotations appear as quotes in their highlight color.

To move the window, drag any blank space in the top row, level with the toolbar
buttons. Double-click that space to maximize or restore the window.

In full screen, move the pointer to the top left corner to show the window
buttons. The green button leaves full screen.

## Bookmark an article or PDF

1. Open an article or stored PDF and click **Article comment and bookmark** in Xaga's toolbar.
2. Choose a color. For example, choose blue for something you want to revisit.
3. Choose **All Items**, then [**Saved**](#filter-collections-and-items) at the top
   of the sidebar, to find your bookmark. Saved shows
   articles and PDFs you tagged, bookmarked, commented on, or annotated, along with their
   annotations as separate rows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/bookmark-dark.png">
  <img src="images/user-guide/bookmark.png" alt="The article bookmark pop-up for A garden for every season, with a comment field above the palette and blue selected.">
</picture>

To change the color, open **Article comment and bookmark** again. To delete the
bookmark, click the trash can, then **Delete Bookmark**. The article or PDF and its
comment stay in your library. For a PDF open in your default viewer, use the
toolbar in Xaga. Some legacy PDFs open without these controls.

To add a whole-article comment, type in the comment field (**Add a comment**) in
the same pop-up. You can do this before choosing a bookmark color. Xaga saves
when you leave the field or close the pop-up. Clear the field to delete the
comment, or press Esc while editing to restore its opening value. An article or
PDF with a comment is under [**Saved**](#filter-collections-and-items), even
without a color. In a read-only library, you can view saved comments and colors.

## Keep a passage and a comment

1. Select text in the reading pane.
2. Choose a highlight color in the palette that appears.
3. If you want to add a comment, type in **Comment**, then click outside the
   annotation controls to close them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/annotation-dark.png">
  <img src="images/user-guide/annotation.png" alt="A passage highlighted in violet, with the comment Try this on my next walk. in the annotation controls.">
</picture>

The highlight and optional comment form an annotation. Choose **All Items**, then
**Saved** at the top of the sidebar, and click the quoted passage in the list to return to its place in the
article. Click the highlight to edit its comment or color. To delete the
annotation, click the trash can, then **Delete Highlight**. If it has a comment, the
button says **Delete Highlight and Comment**.

## Discover related material in Topics

To create a Topic, click **New**, the **+** at the top of the sidebar, and choose
**New Topic…**. Enter a title and optional keywords. When Xaga finds a similar
Topic, you can open it, revise your draft, or create a separate Topic.

Select a Topic in the sidebar to browse articles and annotations that match
its similarity threshold. Click the **Sort** button at the top of the list, then
choose **Most Relevant** to put the closest matches first, or **Most Recent** to
order them by date. A checkmark shows the current order. Use tags
on articles and annotations you want to retrieve by a label you choose.

To browse from an open article or annotation, choose **Topics** in its
Inspector and select a title. The closest Topics appear first. Selecting a
title opens that Topic's list and closes the Inspector drawer if it is open.
Xaga uses each Topic's own threshold to decide which items appear in that
Topic's list.

After upgrading a library with manually added Topic items, look under **Tags**
for the Topic’s name. If that tag already existed, the migrated assignments
appear there too.

## Browse by website or tag

Expand **Sites** and select a website to see articles you already have from
that website. Sites groups saved material; selecting a website does not subscribe
you to its feeds or fetch all its pages.

Tags give articles, stored PDFs, and annotations labels you choose:

1. Open an article or stored PDF and select **Tags** in **Article details**. To tag an
   annotation, click its highlighted passage, choose **Show annotation details**,
   and select **Tags** in **Annotation details**.
2. Tags are grouped by what they start with, which is shown above each group: a
   symbol, a digit (**0–9**), or anything else (**A–Z**). Assigned tags are
   filled, and the others are outlined. Click a tag to assign it; click it again to remove that assignment.
3. To tag from the keyboard, type in **Find or create a tag**. Press **Return** to
   assign the tag that has an accent outline: the one with exactly that name, or
   the only one that contains what you typed. Press **⌘Return**, or click
   **Create “name”**, to create a new tag and assign it. **Return** never creates
   a tag, and neither key removes one. The field then clears for the next tag.
   To rename or delete a tag everywhere, right-click it here or in the sidebar and
   choose **Edit Tag…**. **Show Tags in Sidebar** opens the sidebar to your tags.
4. Expand **Tags** in the sidebar and select a tag to browse its articles, PDFs, and
   annotations. The sidebar selects one tag at a time, like the other collections. To
   browse several tags together, select them in **Browse collections**
   when the sidebar is hidden. Each result must have every selected tag itself;
   tags on an article and its annotations are not combined. Selecting an
   annotation opens its passage.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/tags-dark.png">
  <img src="images/user-guide/tags.png" alt="Following the water with Outdoors and Projects selected in the Tags view of Article details.">
</picture>

A symbol at the start of a tag's name is a simple way to organize your tags,
because tags that start with the same symbol are listed together. Decide what
each symbol means to you. For example, use `@` for people and places, such as `@maria` and
`@office`, and `#` for projects, such as `#kitchen` and `#newsletter`. Type just `@` in
**Find or create a tag** or **Filter library** to see only the tags that contain it.
Any symbol works, and you can rename the tags you already have to match.

Tag assignments save as you change them. Removing a tag from one article or
annotation keeps the tag available elsewhere. Tagging an annotation does not tag
its article or other annotations. Recoloring keeps its tags.

With tags selected, **Unread** shows unread articles with those tags.
**Saved** and **All** show the same items in a Tag view. Clear the tag selection
to return to All Items with the same choice.
Deleting a tag removes its assignments from articles and annotations while
retaining that content; removing one chip assignment only affects its target.
If the tag has a favorite, the confirmation says so, and the favorite stays as
**Favorite Unavailable** until you choose **Remove from Favorites**. Merging two tags
keeps one favorite, for the remaining tag.

### Move articles to another library

You can export articles to a file and import them into another library:

1. Choose which articles to export:
   - For every Saved article, choose **File → Export Saved Articles…**. An article or
     stored PDF is Saved when it has a bookmark, tag, comment, or annotation.
   - For the articles with one tag, open the tag, click the **Edit** button above the
     list, and click **Export Articles…**. You can also right-click the tag in the
     sidebar.
2. Choose where to save the file.
3. Open the other library and choose **File → Import Bookmarks…**. Select the file.

Xaga saves a bookmarks file, the format that web browsers use. It holds each article’s
address, title, summary, dates, bookmark color, and tags. It includes **all** the
tags of each article, even when you export only one tag, so check them before you
share the file.

The file does not hold:

- Article text, images, or PDF files. The other library loads each article from its
  website when you open it.
- Comments and annotations. An article that is Saved only because it has one arrives
  without it. The other library lists the article under **Imported**, but it is not
  Saved there, so exporting the Saved articles of that library leaves it out.
- The tags of an annotation. An article arrives only with its own tags, and exporting
  a tag leaves out an article when only its annotation has the tag.
- Whether you have read the article. New articles arrive marked as read.

Articles in **Trash** are not exported. If Xaga says that some articles couldn’t be
read, the file was saved without them. If there is nothing to export, Xaga tells you
and saves no file.

You can export from a read-only library, and while the index is off or being rebuilt.

When you import, Xaga uses the tags you already have and creates the others. An
article that is already in the library gains the tags in the file and keeps its other
tags, title, summary, comment, and annotations. If the file has a bookmark color for
it, that color replaces the current one. Otherwise its bookmark stays as it is, and a
new article gets no bookmark.

### Find what you imported

Choose **Imported**, between **All Items** and **Trash**, to see every article from the
bookmarks files you imported, including those that were already in your library. The
latest import comes first, under the day you made it. An article that you import again
moves to the latest import and is listed once. Moving an article to **Trash** removes it
from **Imported**, and restoring it lists it again.

When you are done with the list, choose **Clear All Imported…** below it, or right-click
**Imported** in the sidebar. This removes the articles from **Imported** and deletes none.
They stay in your library, with their read status, tags, bookmarks, comments, and
annotations. Only the articles that the current filter lists are removed, and Xaga tells
you how many others stay. You can’t undo it, but importing an article again lists it again.

Importing an article does not make it **Saved** unless the file has a tag or bookmark
color for it. Until you tag, bookmark, comment on, or annotate an article that arrived
without them, **Export Saved Articles…** leaves it out. Articles that you imported before Xaga 0.34 are not listed, and keep
the Blue bookmark that Xaga gave them.

You can also import a bookmarks file from another app. Xaga reads tags that Firefox
exports. As in Firefox, a comma separates two tags, so a tag named “Smith, J” arrives
as two tags, “Smith” and “J”.

## Use the sidebar in a short window

When your window is too short for the section headers and their contents, a
**Collection list** dropdown appears below **Trash**. Choose Favorites,
Topics, Feeds, Sites, Tags, or History from the lists available in your library.
The list scrolls while All Items, Imported, Trash, and the selector stay visible. Section
headers and their numbers of matches are hidden in this layout.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/sidebar-compact-dark.png">
  <img src="images/user-guide/sidebar-compact.png" alt="Topics selected in the compact sidebar below Trash, with the article still open.">
</picture>

Making the window taller restores the expandable section headers and keeps your
chosen section open. Changing the displayed sidebar list does not change the
article you are reading. If you had collapsed every section before shortening
the window, the dropdown initially shows Favorites with indexing on and Feeds
with indexing off. Making the window taller restores the collapsed state
unless you choose another list.

## Filter collections and items

Choose **All**, **Unread**, or **Saved** at the top of the sidebar, above
**All Items**. Your choice applies to the sidebar and to the open list together:

| Choice     | Sidebar collections                                              | Open list                                                                                   |
| ---------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| **All**    | Every collection, by name, with its article count                | Every item                                                                                  |
| **Unread** | Those with unread articles, most unread first, with their counts | Articles you have not read                                                                  |
| **Saved**  | Those with saved items, most saved first, with their counts      | Articles and PDFs you tagged, bookmarked, commented on, or annotated, and their annotations |

Under **All**, **All Items** shows how many articles your library holds, read and
unread, without annotations or items in Trash. It shows 0 for an empty library, and
it updates when you move an article to Trash or restore it. Every other collection
shows how many articles it holds. A folder of favorites counts each article in it once,
even when several of its favorites list the article. Counts of a thousand or more use your system's thousands
separator, such as 6,191. A collection with no articles shows no count. **History**
Collections include articles in Trash in their counts.

Under **Unread**, a **History** Collection counts the articles you visited and then
marked as unread. It stays in the sidebar without a count when there are none.

Xaga starts with **All**. With **Keep main window state between launches** on, it
starts with your last choice when it restores your last view. On macOS, the
**View** menu has the same three choices beside **Show Sidebar**. Use them to
change the filter while the sidebar is hidden.

The choice covers Favorites, Topics, Feeds, Sites, Tags, and History. Collections
with the same count are listed by name, and History keeps its order. Under
**Favorites** and inside each folder, favorites are listed before folders, so
opening a folder does not push them out of view. A favorite
folder is hidden when none of the favorites inside it match. **All Items**, **Imported**, **Trash**, and article favorites always stay available.
Selecting another collection keeps your choice.

The counts update as you read, but collections keep their places until you change the
filter. One with nothing left to read stays, without a number, and one that gains its first
matching item stays hidden. Choose another filter and return to sort and hide again.

While [**Filter library**](#filter-the-library-by-tag-or-words) is active, each section header shows how many of its
collections match in place of its arrow, and numbers of matches are bold. Point at the header to see the arrow. Favorites
counts the favorites, including those in folders, and not the folders.

With **Index documents** off, the sidebar shows no counts and lists every
collection by name. Your choice still filters the open list, and the sidebar
shows every collection.

### Filter the library by tag or words

Use **Filter library**, below the three choices, when you know something about what you
want but not which collection holds it. It looks inside your collections, and
also at their names.

- To read something you tagged, type the tag name in **Filter library** and
  choose it. For example, choose `funny`, open the Topic that looks right, and
  read only its `funny` items. To pick from all your tags instead, click
  **Filter by tags**, the arrow button beside the box.
- To find an article you remember, type a word such as `Citicorp`. Xaga matches
  an item’s title, address, and summary, not the article’s full text. An
  annotation matches by its own title.
- To use both, type the words first and then the tag name. For example, type
  `swamp home` and choose the tag `home`: `swamp` stays in the box as a word.
  Until you choose the tag, everything in the box counts as words.

The sidebar shows the collections that hold matching items, each with its number,
most first. The list you open shows only those items, and **All Items** shows
every match. You can add several tags and an item must carry all of them. The
words work as one phrase. **All**, **Saved**, or **Unread** still applies to the
items.

The sidebar also keeps a collection whose name contains the words, whatever its
items, and highlights the words in the names. A collection kept only for its name
can show 0 and open an empty list. Tags do not match names, and **All**,
**Saved**, and **Unread** do not hide a collection that its name keeps.

Your chosen tags appear below the box. Click one to remove it, or press Backspace
in the empty box to remove the last. **Clear Tags** removes them all and keeps your
words. The filter stays set while you browse. **Trash** and article favorites are not filtered. With **Index
documents** off, words still filter the open list, but tags are unavailable and
the sidebar shows no numbers.

The list you have open does not lose items while you work on them. For example,
if you remove the tag from an article, it stays in the list until you open
another list, change the filter, or refresh.

## Keep a favorite

For an open article, choose **Share → Add to Favorites**, select **Top Level**
or a folder in **Favorite destination**, and click **Add**. The favorite
appears under **Favorites** in the sidebar. You can also right-click an article in
the list and choose **Add to Favorites…**, or **Move in Favorites…** once it is a
favorite.

Right-click a row under **Topics**, **Feeds**, **Sites**, **Tags**, or **Favorites** to open
its context menu, or Control-click it, or focus it and press the Menu key or
**Shift+F10**. The first item opens its form, such as **Edit Topic…** or
**Site Settings…**. Choose **Mark All as Read** to
[mark its articles](#find-and-read-an-article) without opening it. **All Items**, **Imported**, and
**History** Collections offer it too, and **Imported** also offers
[**Clear All Imported…**](#find-what-you-imported). Choose **Add to Favorites…** to give it a favorite, or
**Move in Favorites…** once it has one. Press Escape or click elsewhere to
close the menu, and focus returns to the row. A secondary click does not select
the row. Right-click the header of **Favorites**, **Topics**, or **Feeds** to add to
that section, as with **New** at the top of the sidebar. The menu never deletes a collection; use the **Edit** button above the
list for that. The **Edit** button also offers the other actions on the open
collection, and **Mark All Read** is below the list, so they remain available when the
sidebar is hidden. The **Edit**
button for a tag is available when exactly one tag is open. Choose **Edit Tag…**
on a tag to rename, merge, or delete it, or to
[export its articles](#move-articles-to-another-library). Opening a tag favorite selects only
that tag. In a read-only library you can open a tag
favorite but not change it. The edit form shows the current
favorite location. Choose another location and save to move the favorite, or
click **Remove from Favorites** and save to remove it. **Cancel** leaves
Favorites as they were when you opened the form.

Click the name of a folder in **Favorites** to list everything in it: the items of each
collection, including those in the folders inside it, and your favorite articles. Each item is
listed once, newest first. Click the arrow before the name to expand or collapse the folder
without opening it. Choose **Mark All as Read** from the folder's context menu to mark its
articles without opening it. A folder does not include articles in **Trash**.

Choose **Share → Remove from Favorites** to remove an article from Favorites. Removing a favorite
keeps its destination and your current reading context.

To organize favorites, click **New**, the **+** at the top of the sidebar, and choose
**New Folder…**. Folders can share a title in different locations. For example, you
can have a **Research** folder under both **Work** and **Personal**. If creating,
renaming, moving, or deleting a folder would cause a path conflict, Xaga shows
the conflicting path and keeps the folders in place. You can revise the title or
choose a different destination. **Delete Folder…** deletes only the folder: the items
in it stay in Favorites, in its place. If your library already contains duplicate folder
paths, you can rename or move a folder to resolve them.

Drag a favorite or a folder onto a folder to move it there. To move it out of its folder,
drag it onto the **Favorites** header, or in a short window onto the box at the bottom of the
list. The accent color marks where it will go. Favorites stay sorted, so you cannot drag them
into an order of your own. To move one without dragging, choose **Move to…** from its context
menu.

As you scroll through grouped favorites, their containing folder headings stay
visible at the top of the list. Up to the outermost five folder levels stay
visible; deeper headings scroll with their contents. You can still expand folders
and use their actions while their headings stay in place.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/user-guide/favorite-groups-dark.png">
  <img src="images/user-guide/favorite-groups.png" alt="Favorites scrolled through Sources, with Research and the shortened Background folder heading still visible above it.">
</picture>

In a very short window, the headings can occupy the available list space. Make
the window taller to see the favorites beneath them.

## Save criteria as a Smart Folder

A Smart Folder lists the articles and annotations that match criteria you choose.

1. Click **New**, the **+** at the top of the sidebar, and choose **New Smart Folder…**. To
   create it in a folder in Favorites, right-click that folder and choose **New Smart Folder…**.
2. Enter a **Name**, which is required. Every criterion is optional: choose any
   of Topics, Tags, read status, and colors. A criterion
   left empty or on **Any** does not restrict the results, and a result must match
   every criterion you set.
   - For Topics and Tags, click the field and type to narrow the suggestions,
     then choose one with the arrow keys and **Enter** or a click. Each choice
     appears as a chip. Remove a chip with its delete control or by pressing
     **Backspace** or **Delete**.
   - Under Topics and Tags, choose **all** to list items in every chosen Topic or
     with every chosen Tag, or **any** to list items in at least one of them.
   - For colors, click each color you want; click it again to remove it.
   - A saved Topic or Tag that no longer exists appears as an unavailable chip.
     Remove the chip to use the folder.
   - Choose **Any**, **Unread**, or **Read** for read status.
3. Click **Create Smart Folder**, then select it under **Favorites**.

The folder follows your **All**, **Unread**, or **Saved** choice, as other
collections do, and shows the matching count beside its name. The list stays as it is while you read; use **Refresh library** to update it.
Open the folder's context menu to **Edit Smart Folder…**, **Move to…** another
folder, or **Delete Smart Folder…**. Its **Edit** button above the list offers the
criteria, a **Favorite destination**, and **Delete Smart Folder…**. Deleting it keeps the matching articles and
annotations.

Xaga names the affected Smart Folders before you delete a Topic or Tag or merge
Tags. Deleting a Tag removes it from the criteria of those folders, and merging
Tags replaces it with the merged Tag. A folder whose only criterion was the deleted
Tag has no criteria left and lists every article and annotation; the confirmation
names those folders. You can’t undo a merge: everything with either Tag has the
merged Tag, and Xaga keeps no record of which one it had. Deleting a Topic leaves an affected folder showing an error
until you edit its criteria. Smart Folders are available while **Index documents**
is on.

Smart Folders no longer offer document type or date criteria. Upgrading a library
removes them from its Smart Folders, which then list the items that match their
other criteria.

## Adjust Settings

Open **Xaga → Settings…**. Settings are shared across your libraries on this
machine. Switches save immediately. Numeric fields save when you leave the field,
press Enter, or close Settings. Invalid input or a failed save keeps Settings
open; the input remains available for correction or retry.

### General

Use **Switch Library** to choose another library folder. **Refresh all feeds on
start-up** automatically contacts subscribed websites when Xaga starts; a change
applies on the next start. **Show PDFs in the reading pane** chooses between the
reading pane and your default PDF app.

Under **Size limits**, **Maximum import file size** applies to feed and bookmark
import files (default 64 MiB). **Maximum feed response size** applies to each
fetched feed, edited in MiB (default 10 MiB), counting decompressed bytes
when compression is enabled. Larger limits allow larger inputs and can use more
memory. Changes apply to the next import or feed operation.

Under **Timeouts**, **Article load timeout** bounds article-loader operations,
including image recovery; **Feed request timeout** covers connection, response,
and body reading for each feed. Both default to 10 seconds. Longer timeouts give
slower websites more time but delay reporting failure. Changes apply to new
loader operations or the next feed add, refresh, or import. Feed size and timeout
fields retain their existing limits, including zero. Feed size accepts fractional
MiB that equal a whole number of bytes; timeouts accept whole seconds.

While Xaga loads a page, a bar inside the address bar fills over the **Article load
timeout**. It fills completely when the page is ready, which is usually sooner.
Meanwhile, **Reload this page** becomes **Stop loading this page**. If you stop a page
or it cannot load, Xaga keeps showing the saved article. If the article has no saved
body, **Reader** shows its summary instead.

### Appearance

**Theme** sets a light or dark appearance, or follows macOS.

**Improve color contrast** adjusts the macOS colors that are hard to read, such
as secondary text and red buttons. It is on by default. Turn it off to use the
macOS colors unchanged.

Under **Reading**, **Default article view** selects **Summary** or **Reader**.
Xaga starts in **Summary** and remembers your choice. **Summary** shows the
saved summary. If there is none, such as when you follow a link to a page you
haven't saved, Xaga opens the article in **Reader** instead. **Reader** shows the
publisher page in the reading pane and fetches it if the body is missing. You can also request the page with
**Reload this page** or **Show original site**.

When you close the original site’s window and its page differs from your saved
article, Xaga asks whether to update the article. **Update** replaces the saved title,
text, and images, and you can’t undo it. Your tags, bookmark, highlights, and comments
stay. **Keep Old** leaves the article as it was.

To set a preference for one Feed, open **Edit Feed** and select **Summary** or
**Reader** under **Default article view**. Choose **Use Global Default** to
inherit the setting in Appearance. Xaga uses the preference of the Feed you
opened the article from.
Articles opened from **All Items** use the global default.

Use the selector to the left of **Reload this page** in the article toolbar to switch between
**Summary** and **Reader**. When space is short, the selector shows an icon for the current view. In a narrow reading pane, the selector and the article's buttons move to a
row below the address bar. When the article covers the list, they are at the top of the
window, beside **Close article**. **Back** and **Forward** return to each article in the view
you last used there, even if a default has changed since. Articles in history
saved by Xaga 0.30 or earlier use the current default. Opening an article again
from a list starts in its default view, except from a **History** Collection, which
[opens it in the view you last used on that visit](#revisit-articles-with-history).

If an article has no saved body, Xaga downloads it whenever the article is shown
in **Reader**. In Trash and in a read-only library, Xaga shows the downloaded body
without saving it. You can switch views in a read-only library. Editing a Feed's
default requires write access.

The font, font size, and line height controls adjust the reading presentation.

### Privacy

**Keep main window state between launches** is off by default. Turn it on to
save main window data, including the last visible article titles and sidebar
state, on this Mac. Changes apply after you quit and reopen Xaga. Turning it
off deletes the saved data. If the main window is using that data, Xaga deletes it
the next time you open the app. Website session preferences apply separately.

**Enable EasyPrivacy** is on by default and keeps a local copy of the EasyPrivacy
tracking filter list for your macOS account. Xaga uses the same copy across
libraries. **EasyPrivacy update interval** controls how many days Xaga waits
between checks for a new list. The default and minimum are four days. Xaga
checks at launch when EasyPrivacy is enabled and the interval has elapsed.
New article loads use supported rules to block tracking requests. Turning it off
allows those requests to proceed under the other loader settings.

**Send referring URLs for feed redirects** is off by default. Enabling it lets
redirect destinations learn the previous feed URL and may help feeds that
require it. **Allow compressed feed transfers** is also off by default. Enabling
it advertises gzip support to feed websites, revealing another client capability
in exchange for potentially smaller transfers. The feed size limit still counts
decompressed bytes. Both changes apply to the next feed add, refresh, or import;
they do not change article-loader headers or compression.

**Load remote images** is off by default. Leave it off to read text without
browser image requests. Image hosts can use these requests to track visits.
Publisher JavaScript can still request image data if you allow it.

**Save article images for offline viewing** works when **Load remote images**
is also on. Xaga saves the images that the page has already downloaded, without
requesting them again. Images that the page had not loaded, such as those far down a
long article, may be missing. Xaga can make additional requests for site icons and
missing article images. Those requests can form a pattern specific to Xaga. Reopening
a saved article displays images already in your
library without requesting them again. The image controls apply to new loader
windows and new recovery attempts.

**Allow publisher JavaScript** is off by default. Enable it if an article
needs scripts to display its content. This also lets publishers run tracking
scripts. The choice applies app-wide to newly opened article loader windows.
Reopen a loader window to use the new preference. Image saving has its own
control.

**Keep website sessions** lets listed websites retain cookies and site data in
isolated sessions, for example to stay logged in. Persistent sessions require
macOS 14 or later. Reopen existing loader windows after changing this list.
Removing a website asks first, then deletes its cookies and site data right away. If a loader window
is using the data, Xaga deletes it after you close the window. If the deletion
fails, Xaga tries again the next time you open the app.

**Allow IndexedDB** is off by default on macOS. Turning it on applies to all
newly opened article loaders. Website scripts can store information such as
a visitor identifier in a
browser database called IndexedDB. If you keep a website’s session, its scripts
can read saved identifiers on later visits and recognize your browser. Turning
off **Allow publisher JavaScript** prevents scripts from using the database in
new loaders. Previously saved website data stays in place.

If a website script stores an encryption key in IndexedDB, WebKit may ask you
to approve access to the **Xaga WebCrypto Master Key** in your macOS keychain.
WebKit uses that key to protect encryption keys saved by websites. If Xaga
can’t enforce the IndexedDB restriction, it stops the affected load.

Xaga keeps a log while it runs and deletes it when you quit. After a crash or
forced quit, the log stays in `~/Library/Logs/xaga` on macOS so that you can attach
it to a bug report. It stays while you next use Xaga and is deleted when you quit.
The log records what failed without the addresses or titles of your articles, Feeds,
and bookmarks.

### Security

**Allow unencrypted HTTP** is off by default. Enabling it allows HTTP requests
routed through Xaga’s proxy; traffic can be read and changed in transit. With this
setting on or off, Xaga changes `http://` to `https://` when it saves an address or
requests a feed. The setting still applies when a website redirects to HTTP.
**Allow HTTPS connections on other ports** is also off by default: CONNECT
tunnels are restricted to port 443. Enabling it permits tunnels to any port,
increasing the services a website can reach. Address checks still apply, but the
proxy cannot inspect traffic inside a tunnel. These changes apply to new proxy
requests or tunnels, leaving existing connections unaffected. These controls
cover feeds and article-loader requests that use the proxy; WebKit can bypass
the proxy for some local requests, so they do not govern all webview traffic.

**Maximum redirects** defaults to 3 and accepts 0–10. It covers feeds and the first
page load of an article. Zero refuses the first redirect; higher values follow more
website-selected destinations. If an article’s address redirects too many times,
Xaga stops the load and tells you. Changes apply to the next feed add, refresh, or
import and to the next article load. After an article’s first page starts loading,
the setting does not limit redirects for links you follow in a website window,
embedded frames, or images.
