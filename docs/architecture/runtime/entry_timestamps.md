# Entry timestamps

Xaga dates each feed Entry from what the publisher stated about that Entry. The
date appears in lists, orders them, and decides Smart Folder date criteria.
[Feed timestamps](feed_refresh.md#feed-timestamps) covers the Feed's own dates.

## Rule

An Entry's date is the first of these that exists:

1. The update time the publisher stated for the Entry.
2. The publication time the publisher stated for the Entry.
3. The time Xaga first saw the Entry.

Use the third value only when the publisher stated neither of the first two.

- A date that describes the feed or channel as a whole is not a statement about
  an Entry. It never becomes an Entry's date, even when the parser copies it
  onto each item.
- A value Xaga cannot parse counts as not stated.
- The time Xaga first saw an Entry is stored separately from the publisher's
  times. Later refreshes do not change it, and Xaga never saves it as a time the
  publisher stated.
- One implementation of this rule serves every list, ordering, and Smart Folder
  date criterion, so they cannot disagree.

## Publisher times by format

| Format    | Publication time                            | Update time     |
| --------- | ------------------------------------------- | --------------- |
| Atom      | `<published>`; `<pubDate>` in an Atom entry | `<updated>`     |
| RSS 2.0   | item `<pubDate>`; item `dc:date`            | none            |
| RSS 1.0   | item `dc:date`                              | none            |
| JSON Feed | `date_published`                            | `date_modified` |

RSS 2.0 and RSS 1.0 items have no update time, so their date is their
publication time. The RSS 2.0 `<lastBuildDate>` belongs to the channel. The
`feed-rs` parser copies it onto every item as that item's update time
(`feed-rs` 1.5.3, `parser/rss2/mod.rs:76-78`), and Xaga must not use it.

## Saved representation

The saved Feed (`<hash12>.atom`) keeps each Entry's `<published>` and `<updated>`
and one Xaga field in the `urn:xaga:atom` namespace.

- `<published>` holds the publication time when the publisher stated it.
- `<updated>` holds the update time when the publisher stated it. The saved Atom
  entry always has the element. When the publisher stated no update time, it
  holds the time Xaga first saw the Entry, and the Entry carries the Xaga field
  `update_placeholder` set to `true`.
- A placeholder is not an update time. Entry rows built from the saved Feed give
  that Entry no update time and use the placeholder as its creation time, so its
  date comes from the publication time, then from this first-seen time.
- A refresh keeps the Entries the saved Feed already holds, so a placeholder
  does not change.
- An Entry saved without the field has the publisher's `<updated>`. Xaga does not
  correct Entries saved before the field existed.

The Entry file (`entries/<hash12>.md`) records `created`, the time Xaga first
saved the Entry, `published`, and `updated`. Refresh writes `updated` only when
the publisher stated it.

## Related documentation

- [Feed timestamps](feed_refresh.md#feed-timestamps) defines the Feed's dates.
- [Smart Folder criteria](../library/organization_model.md#smart-folder-criteria)
  uses the same date for evaluation and display.
- [Handling untrusted remote content](../security/handling_remote_content.md)
  covers parsing feed XML.
