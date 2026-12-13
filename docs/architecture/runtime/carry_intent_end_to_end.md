# Xaga commands and queued jobs

See [Definition of Priority](definition_of_priority.md) for how jobs are
assigned to scheduling tiers.

- **Commands queue work after saving.** The Tauri command writes through core,
  then queues the typed embedding-service job itself (`state.enqueue(Tier::…,
  Job::…)` in `src-tauri/src/commands/`). Filesystem events do not replace this
  communication.
- **Jobs include information the command already has.** `SyncState` carries the
  saved values in a `StatePatch`, avoiding another file read. `AddMember` and
  `RemoveMember` carry the individual membership change instead of requiring a
  full comparison (`Job` in `crates/xaga-core/src/embeddings/`).
- **Bulk actions use batch jobs.** `SyncStateBatch` and `UpsertEntryBatch` write
  many rows per database commit, at most `INDEX_BATCH_SIZE` (64) Entries at a
  time. Producers queue one bounded job at a time or several in order. Each
  successful batch write of read status sends one `unread:changed` event
  containing the Entries whose read status changed in that write. Individual
  changes send a one-entry array. Upserts keep their follow-up embedding.
  `UpsertEntryBatch` carries the same values as `UpsertEntry`.
- **`SyncStateBatch` reads the saved values.** It carries Entry IDs and copies
  read status and color from the files when it runs. A batch is queued after all
  of its files are saved, so a later change to one of them can be saved and
  queued first. Carrying the older values would then overwrite it.
- **Mark all read saves first, then indexes.** `mark_entries_read` saves each
  Entry through the writer with at most eight writes in progress, so another
  change's write waits behind at most those. It queues the next batch only after
  the previous one is indexed, so another change waits behind at most one batch
  in the embedding queue. Saving does not wait for the index. The command returns
  the Entries it could not save, and the others stay saved.
- **Add Feed queues new articles as batches.** `add_feed` calls
  `add_feed_and_index` (`src-tauri/src/commands/feed_ingest.rs`), which saves the
  feed and its new articles through core and then queues `queue_feed_indexing`:
  the articles as Interactive `UpsertEntryBatch` jobs in saved order, each
  queued as soon as its Entries' tags are resolved and each article's embedding
  following at Regular priority, then the feed's own
  Regular `EmbedFeed`. Queuing is separate from adding so that other feed
  producers can use it. An article whose saved tag assignments cannot be resolved
  is skipped and logged without discarding the others, and recovery indexes it
  later from its saved file. A saved feed whose first refresh failed is refreshed
  again from its saved address and queues the same way.
- **Feed import adds feeds through the same function.** `import_feeds` calls
  `add_feed_and_index` for each OPML feed, so each fetched feed's articles are
  queued as soon as it is fetched, without waiting for the later feeds, and each
  imported feed queues its own embedding. Feed fetching settings and the unread
  and bookmarked sets are read once for the whole import (`FeedFetch`).
- **Bookmark import saves first, then indexes in batches.** After
  `import_bookmarks` has saved every bookmark file, new Entries queue through
  `enqueue_entries` as Interactive `UpsertEntryBatch` jobs, with each embedding
  following at Regular priority. Existing Entries that only received a color
  queue as `SyncStateBatch`, one batch at a time, copying the saved color. Their
  files stay authoritative, and recovery repairs the index after an interruption.
- **External changes use recovery.** Migrations and external editors such as
  Obsidian have no command handler reporting their changes. Recovery reconciles
  the saved files on its next run; these changes are not synchronized live.
