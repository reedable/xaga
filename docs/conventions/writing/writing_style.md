# Xaga terminology and UI copy

## Terminology

| Meaning                                                                     | Term in prose                                                                            |
| --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| Person using the product                                                    | user                                                                                     |
| The application                                                             | Xaga                                                                                     |
| UI area displaying article content                                          | reading pane                                                                             |
| Assistive technology that announces content                                 | screen reader                                                                            |
| Software sending HTTP requests                                              | HTTP client                                                                              |
| One running application process                                             | Xaga process                                                                             |
| Saved web article                                                           | article; use `Entry` or `Article` when discussing those exact code types                 |
| Short text describing an article, Topic, or Feed                            | summary; `summary` in code. In UI copy, “Keywords” for a Topic, “Description” for a Feed |
| Highlighted passage and optional comment                                    | annotation; use `Annotation` for the code type                                           |
| Inspector view showing Topics similar to an inspected article or annotation | Topics view                                                                              |
| External website where an article was published                             | website                                                                                  |
| List of saved articles sharing a website hostname                           | articles from that website                                                               |
| Navigation section listing those websites                                   | Sites section                                                                            |
| Domain object and sidebar component for that navigation                     | `Site` data type and `SiteList` component, respectively                                  |
| Fixed-schema record in a database table                                     | database row; do not use “row” for an article in a UI list                               |
| Whether an article is read or unread                                        | read status; keep exact field names such as `is_unread` in code formatting               |

## UI copy

Distinguish operations as well as nouns. [Destructive
actions](../interface/destructive_actions.md) defines Delete, Remove, Move,
Clear, Merge, and Update. Removing a favorite does not delete its destination.
Removing a tag from one article does not delete the tag definition. Saved includes tagged, bookmarked,
commented, and annotated articles, plus annotations as independent results
within the current list. Name the specific Xaga object the action changes.

Capitalization follows the shared
[writing style](https://github.com/reedable/reedable/blob/main/docs/writing/writing-style.md#capitalization):
title style for the visible text of buttons and menu items, sentence case for
tooltips and other labels. “library” is a common noun, so sentence-case text keeps
it lowercase except at the start: **Refresh library**, **Search library…**. In
title case it is capitalized like any noun: **Switch Library**.

### Ellipses

An ellipsis says that something is still to come.

| Text                                                | Ellipsis | Example           |
| --------------------------------------------------- | -------- | ----------------- |
| A command that needs another step before it acts    | Yes      | **Edit Feed…**    |
| A command that acts immediately                     | No       | **Move to Trash** |
| Progress that is still under way                    | Yes      | “Loading tags…”   |
| A placeholder, which describes what a field accepts | No       | “Enter URL”       |

The rule for commands is
[Apple's](https://developer.apple.com/design/human-interface-guidelines/menus). Apple
states none for placeholders, but nearly all of those in its apps have no ellipsis.

Type the ellipsis character (…), not three periods.

## Related conventions

- [Xaga documentation](documentation.md) describes the documentation and training layout.
- [Training maintenance](../../training/README.md#writing-lessons) defines lesson and quiz guidance.
- [Xaga domain vocabulary](../vocabulary/semantic_vocabulary.md) and
  [conventional vocabulary](../vocabulary/conventional_vocabulary.md) define symbol naming.
