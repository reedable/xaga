# Entry timestamps

Xaga dates each feed Entry from what the publisher stated about that Entry. The
date appears in lists and orders them.
[Feed timestamps](feed_refresh.md#feed-timestamps) covers the Feed's own dates.

## Rule

An Entry's date is the first of these that exists:

1. The update time the publisher stated for the Entry.
2. The publication time the publisher stated for the Entry.
3. The time Xaga first saw the Entry.

Use the third value only when the publisher stated neither of the first two.

Xaga picks the first of these that is not after the time of evaluation. A
publisher time in the future is skipped, so the Entry takes the next value. When
every value is missing, invalid, or in the future, the Entry has no date. A time
equal to the time of evaluation counts. Xaga evaluates the rule each time it
builds a list payload or orders a list, and it does not change what is saved,
so an Entry whose publisher time was in the future takes that time once the
clock reaches it. This applies to Entries, including those saved before the
rule existed, and not to other entity types.

- A date that describes the feed or channel as a whole is not a statement about
  an Entry. It never becomes an Entry's date, even when the parser copies it
  onto each item.
- A value Xaga cannot parse counts as not stated.
- The time Xaga first saw an Entry is stored separately from the publisher's
  times. Later refreshes do not change it, and Xaga never saves it as a time the
  publisher stated.
- One implementation of this rule serves every list and ordering, so they cannot
  disagree. It is `effective_at` in
  [`domain.rs`](../../../crates/xaga-core/src/domain.rs), and list payloads carry
  its result. The WebView repeats the precedence for entities that arrive without
  that result, in `getEntityDate` in
  [`formatDate.ts`](../../../src/utils/formatDate.ts). Change both together.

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

The saved Feed (`<hash12>.atom`) keeps the publisher's times in the Atom
elements that name them and Xaga's own time in the `urn:xaga:atom` namespace.

| Fact                                  | Saved as                                   | When the publisher stated none |
| ------------------------------------- | ------------------------------------------ | ------------------------------ |
| Publication time the publisher stated | `<published>`                              | the element is absent          |
| Update time the publisher stated      | `<updated>`                                | `1970-01-01T00:00:00Z`         |
| Time Xaga first saw the Entry         | `created` in the `urn:xaga:atom` namespace | not applicable                 |

Atom requires `<updated>` on every Entry, and the Atom library always writes it
and reads a missing one as `1970-01-01T00:00:00Z`. Xaga uses that value to mean
the publisher stated no update time, and it treats a stated time of exactly
that value the same way. An unparseable `created` counts as no time.

The Entry's date is the `<updated>` time, then the `<published>` time, then the
`created` time, taking the first that is a time and is not in the future. A refresh keeps the Entries
the saved Feed already holds, so `created` does not change. Xaga does not
correct Entries saved before the `created` field existed.

The Entry file (`entries/<hash12>.md`) records `created`, the time Xaga first
saved the Entry, `published`, and `updated`. Refresh writes `updated` only when
the publisher stated it.

## Byline

The Reader's byline shows the publication time the publisher stated, taken from
the Entry file's `published`, never the effective date above. It omits a missing,
unparseable, or Unix-epoch value. Authors come from the saved Feed's `<author>`
names through `read_article_authors`, in source order. An RSS 2.0 `author` value
shows only its display name, as in `jane@example.org (Jane Doe)`. The parser
stores that value in the email slot under the placeholder name `author`; Xaga
omits email addresses and the placeholder. An article with no saved Feed entry
has no authors. The lookup reads every saved Feed, so the article opens without
waiting for it and the Reader adds the names when they arrive.

## Related documentation

- [Feed timestamps](feed_refresh.md#feed-timestamps) defines the Feed's dates.
- [Handling untrusted remote content](../security/handling_remote_content.md)
  covers parsing feed XML.
