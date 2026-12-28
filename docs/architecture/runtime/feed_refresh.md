# Feed refresh

One `refresh_all_feeds` request returns `{ feeds, failures }`. `feeds` contains
successful refreshes, including feeds with no new articles. Each failure carries
its saved feed ID and title, a stable error code, and the domain error's safe
message. Native logs record the kind of failure
without naming the feed.

A refresh fetches and saves up to eight feeds at once (`REFRESH_CONCURRENCY`,
`crates/xaga-core/src/persistence/feeds.rs`). When one finishes, the next starts, so a
slow feed holds up only its own place. Feeds on the same host have no separate limit.
For each feed, [DOMPurify sanitizes the HTML](../security/handling_remote_content.md#parsing)
in a hidden window before anything is saved, within 30 seconds. A feed that cannot be
sanitized fails its refresh, and its saved files do not change.
For each feed, new articles are saved before its `.atom` file. An article that is new in
two feeds is created once, and both list it. Results, failures, and queued articles
follow the order the feeds were read, not the order they finished. The
[resource bounds](../security/fetching_remote_content.md#resource-bounds) give the
worst-case time and memory.

Successful feeds still emit per-feed updates. After all feeds are fetched, the
refresh queues the newly created articles of every successful feed together, as
Interactive batches, then each feed's embedding. Add Feed uses the same indexing
step (`queue_feeds_indexing`, `src-tauri/src/commands/feed_ingest.rs`). The
articles are saved before they are queued, so an interrupted refresh leaves their
files for [recovery](crash_consistency.md) to index. The aggregate refresh event
remains unchanged. A failed feed does
not discard another feed's success. The frontend retains its current ListView
membership until the existing explicit navigation/filter/refresh rules apply.

The feed hook sends one consolidated notification to the shared error sink per
failed pass, naming affected feeds and reasons and directing the user to Refresh
to retry. Whole-request failures use the same surface. Cancellation produces no
notification; loading state clears in every outcome. Both toolbar spinners follow
the request lifetime rather than a timer. No all-success message is inferred from
an empty success list.

When Refresh on startup is enabled, the main layout performs one refresh after
initial settings and writable library mode are known. Read-only startup skips
this automatic write. Manual refresh uses the same hook and error contract;
backend refusal remains authoritative if a residual request reaches it.

Add Feed can retain a saved subscription when the first refresh fails. The
command returns the saved Feed ID with the failure, and a retry refreshes that
ID using its saved address. The form retains the ID across later name or
favorite failures so it can resume the unfinished step. Adding or renaming a
Feed returns the committed Feed even when reading favorite state for its
projection fails.

## Feed article view

The local Feed Atom document stores an optional `<xaga:article_view>` extension
in `urn:xaga:atom`. The values are `summary` and `reader`. An absent extension
inherits the account's global default. The serialized Feed settings write
updates the title and preference together. Clearing the preference removes the
extension. The Feed projection reads it from the Atom file. The embedding row
has no copy of the preference.

Publisher XML cannot set the extension. A refresh merges outside the Feed writer
lane, then copies the current preference from the saved file on that lane before
writing the refreshed document. This also preserves an override cleared during
the fetch.

## Feed description

A refresh saves the publisher's description as the Atom `<subtitle>`: the RSS
`<description>`, the Atom `<subtitle>`, or the JSON Feed `description`. The saved
value is one line of escaped text. After DOMPurify, `html_to_text` (`crates/xaga-core/src/html_text.rs`)
removes tags and decodes character references, and `escape_html` escapes the result:
`<p>Q&amp;A for &lt;curious&gt; readers</p>` is saved as
`Q&amp;A for &lt;curious&gt; readers`. The embedding and **Edit Feed** use the text
`Q&A for <curious> readers`. A successful refresh of a feed without a description
removes the saved one, and a failed refresh leaves it.

The Feed's embedding covers its title and description. Saving a different
description, or removing it, replaces the vector.

## Unchanged Feeds

A refresh that would save the same contents does not write the Feed file. The file keeps
its modification time, so the
[details in the index](../library/library_layout.md#data-ownership-and-derived-indexes)
stay current. A Feed without a publisher date gets a new local time at each refresh, so
its file is always written.

## Feed timestamps

This section covers the Feed's own dates. [Entry timestamps](entry_timestamps.md)
defines how each Entry is dated.

`Feed.created_at` records the saved `.atom` file's creation time. Before the first
replacement, the writer copies that time into `<xaga:created_at>` in the
`urn:xaga:atom` namespace and preserves it on subsequent writes. Existing files
without the extension use their current filesystem creation time.

The local Atom `<updated>` carries the publisher's Atom `<updated>` or RSS
`<pubDate>` when available. The local `<xaga:publisher_updated>` flag distinguishes
that value from the local time required in the Atom document when the publisher
omits a date. Files written before 0.18 lack this flag and gain a publisher
timestamp on their next dated refresh.

Semantic search reads both timestamps from the Feed's LanceDB row. Feed indexing
uses the current time for the row's `updated_at` when the publisher date is
missing. Recovery reconciles Feed dates independently of vector inputs and
regenerates fallback timestamps for undated feeds. Date and favorite metadata changes
reuse the existing vector when the title and summary are unchanged.

## Articles permanently deleted from a Feed

Empty Trash marks only matching entries in saved Feeds with
`<xaga:deleted>true</xaga:deleted>` in the `urn:xaga:atom` namespace.
Feed membership, unread counts and Saved counts exclude marked entries. A refresh preserves
the marker in its Feed and matches it by normalized article URL, including
when the publisher changes the upstream Entry ID. Entry creation rechecks
Feed suppression inside the Entry writer lane. Other Feeds can still discover
the URL if they have no matching marker.

Move to Trash and Restore preserve saved Feed memberships. Feed discovery keeps
an article in Trash until the user restores or permanently deletes it.
