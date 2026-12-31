# Xaga domain vocabulary

Use `entity` or the concrete type name (`Entry`, `Annotation`, `Topic`, `Feed`, or
`Site`) for Xaga domain objects. Call the browsing UI `ListView`. See
[Collections and identity](../../architecture/library/organization_model.md#collections-and-identity)
for the type hierarchy, retained storage names, and UI labels.

Xaga examples include `md_to_entry`, `find_entry_by_url`,
`filter_entries_by_author`, and `entries_by_id`. See
[Conventional vocabulary](conventional_vocabulary.md) for Xaga's uses of
`load` and `map`.

## Collection

A **Collection** is something the user opens to browse the items in it: a Feed, Topic,
Site, Tag, Smart Folder, History period, or favorite folder, or All Items, Imported, or
Trash. Feeds is the sidebar section that lists every Feed, not a Collection. Call All
Items, Imported, and Trash by name; they have no name as a group.

## Favorite

- A **favorite** is a saved reference to an article, Feed, Topic, Tag, Site, History
  period, or Smart Folder, listed in **Favorites**. Do not call it a pin or a shortcut.
- **Favorites** is the navigation feature that lists favorites, and the library file
  that stores them. See the [favorites store](../../architecture/library/favorites.md).
- A **favorite folder** is a folder inside Favorites, and a Collection of what the favorites
  in it list. It is not itself a favorite. `group` is its name only in the file and in the
  code that edits the tree of favorites.

Use **shortcut** only for a keyboard shortcut.

## Message

A **message** is anything sent on a queue.

## None

Never use `None` to indicate "Unknown".

## Index and cache

Use the component name when describing its behavior.

- **LanceDB** is Xaga's derived library index. Xaga queries it for entity
  lists, search results, and unread counts. See the
  [library layout](../../architecture/library/library_layout.md).
- **IndexedDB** backs Xaga's WebView view-state cache. For example, Xaga can
  reuse a saved list snapshot while it reads current results from LanceDB. See
  [ListView behavior](../../architecture/interface/list_view.md).
