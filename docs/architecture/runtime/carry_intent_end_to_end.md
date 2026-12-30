# Xaga commands and queued jobs

See [Definition of Priority](definition_of_priority.md) for how jobs are
assigned to scheduling tiers.

- **Commands queue work after saving.** The Tauri command writes through core,
  then queues the typed embedding-service job itself (`state.enqueue(Tier::…,
  Message::…)` in `src-tauri/src/commands/`). Filesystem events do not replace this
  communication.
- **Jobs include information the command already has.** `UpdateState` carries the
  saved values in a `StatePatch`, avoiding another file read. `SetEntryTag` and
  `SetAnnotationTag` carry the individual assignment change instead of requiring a
  full comparison (`Message` in `crates/xaga-core/src/embeddings/`).
- **Bulk actions use batch jobs.** `UpdateStateBatch` and `UpsertBatch` write
  many rows per database commit, at most `INDEX_BATCH_SIZE` (64) Entries at a
  time. Producers queue one bounded job at a time or several in order. Each
  successful batch write of read status sends one `unread:changed` event
  containing the Entries whose read status changed in that write. Individual
  changes send a one-entry array. Upserts keep their follow-up embedding.
  `UpsertBatch` carries the same values as `Upsert`.
- **`UpdateStateBatch` reads the saved values.** It carries Entry IDs and copies
  read status, color, and import date from the files when it runs. A batch is queued after all
  of its files are saved, so a later change to one of them can be saved and
  queued first. Carrying the older values would then overwrite it.
- **Mark All Read saves first, then indexes.** `mark_entries_read` saves each
  Entry through the writer with at most eight writes in progress, so another
  change's write waits behind at most those. It queues the next batch only after
  the previous one is indexed, so another change waits behind at most one batch
  in the embedding queue. Saving does not wait for the index. The command returns
  the Entries it could not save, and the others stay saved. `clear_imported` removes import
  dates the same way (`save_entries`).
- **Add Feed queues new articles as batches.** `add_feed` calls
  `add_feed_and_index` (`src-tauri/src/commands/feed_ingest.rs`), which saves the
  feed and its new articles through core and then queues `queue_feeds_indexing`:
  the articles as Interactive `UpsertBatch` jobs in saved order, each
  with each article's embedding following at Regular priority, then the Feed's own Interactive `Upsert`. The Feed embed follows at the same tier without blocking the row write. Each article carries its tag IDs from the saved
  snapshot. Queuing is separate from adding so other feed producers can use
  it. A saved feed whose first refresh failed is refreshed again from its saved
  address and queues the same way.
- **Feed import adds feeds through the same function.** `import_feeds` calls
  `add_feed_and_index` for each OPML feed, so each fetched feed's articles are
  queued as soon as it is fetched, without waiting for the later feeds, and each
  imported Feed queues its own upsert and embed at Maintenance. Feed fetching settings and the unread
  and bookmarked sets are read once for the whole import (`FeedFetch`).
- **Bookmark import saves first, then indexes in batches.** After
  `import_bookmarks` has saved every bookmark file, new Entries queue through
  `enqueue_entries` as Interactive `UpsertBatch` jobs, with each embedding
  following at Regular priority. Existing Entries that only received a color,
  tags and an import date queue as `UpdateStateBatch`, one batch at a time, copying the
  saved color and date. The import reports its result after the index has them, so that
  an open Imported list can read again. Each
  tag that such an Entry gained queues before its batch as `SetEntryTag`, because the
  service must remember it over an earlier removal of the same tag. Their
  files stay authoritative, and recovery reconciles the index after an interruption.
- **External changes use recovery.** Migrations and external editors such as
  Obsidian have no command handler reporting their changes. Recovery reconciles
  the saved files on its next run; these changes are not synchronized live.

## What a message carries

A queued message can run after a newer change has reached the index. What the
message does to the row decides what it carries and what it may write.

| Effect on the index                | Carries                                   | Messages                                                                                  |
| ---------------------------------- | ----------------------------------------- | ----------------------------------------------------------------------------------------- |
| Creates or replaces a projection   | The object the producer saved or read     | `Upsert`, `UpsertBatch`, `ReconcileAnnotations`                                           |
| Completes a vector                 | The object whose text is embedded         | `UpdateVector`                                                                            |
| Applies one change                 | The identity and the new value            | `UpdateState`, `ReconcileBookmark`, `ReconcileComment`, `SetEntryTag`, `SetAnnotationTag` |
| Copies what is saved now           | The identity; the consumer reads the file | `UpsertSavedEntry`, `UpsertSavedTopic`, `UpdateStateBatch`, `ReconcileArticleTrash`       |
| Sets a complete membership         | The owner and every member                | `UpdateFeedMembers`, `ReconcileFeedMembers`                                               |
| Deletes or continues a tag process | The identity                              | `Delete`, `DeleteBatch`, `DeleteTag`, `ContinueTagConversion`                             |

- **A carried object must not undo a newer change.** An `Upsert` must not restore
  an older title, content, read status, or color, or recreate a deleted row.
- **Vector completion changes only the vector.** `UpdateVector` skips a missing row and a
  row whose checksum differs from its input. The message that writes the row owns
  its creation and its other columns.
- **Carrying an object does not bound memory.** Queued objects hold their content
  until they run, so the producer has to limit how many it queues.

Routine recovery follows the first rule by queuing `UpsertSavedEntry` and `UpsertSavedTopic`.
The user can change an article or Topic while its message waits, so the consumer
reads the file when the message runs. It skips a file that is gone. See
[Queued vector completion](crash_consistency.md#queued-vector-completion).

A build of the whole index queues neither objects nor IDs. Its scan passes rows to the
service through a channel that holds one batch, and the scan waits while the channel is
full. A row can still be older than a change that the service has already applied. The
service therefore notes the ID in each message it handles while the scan runs. When a batch
contains a noted record, the service writes that record from its file instead. See
[Stages of a build](crash_consistency.md#stages-of-a-build).
