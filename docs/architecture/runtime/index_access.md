# Index access

The library index is a copy of what the library files contain. This document describes how
app commands read it, and how the app reports that it cannot be read.
[Crash consistency](crash_consistency.md) describes how the index is kept correct.

## One access path

App commands read the index only through `AppState::open_index`
(`src-tauri/src/library_index.rs`). In one place, it:

1. Takes the shared `indexing_reads` guard. While the command holds the returned
   `IndexRead`, indexing cannot be turned off and a rebuild cannot delete the index.
2. Checks the [index status](#index-status), which covers the indexing setting and a
   library upgrade. If the index is not ready, the command returns that error.
3. Moves the handle to the latest saved version.

A command takes the guard once. A second read of the same lock can wait forever behind a
waiting writer, so helpers receive the open index instead of opening it again. Core query
functions also receive a handle and do not open their own.

These reads do not use this path: the CLI, recovery, the embedding service, Tag
conversion, and library upgrades.

## Freshness

Every read sees the changes that were saved when it started. LanceDB handles stay at one
version until `EmbeddingsDb::reload` moves them, and clones of a handle share that version.

- **With write access**, the app's handle is a clone of the embedding service's.
- **In a read-only window**, the handle has its own connection. The refresh is what shows
  the changes that another Xaga process saved.

[Design scale](design_scale.md#index-refresh-on-every-read) has the cost of a refresh.

## Index status

The index and the search model fail separately, so each has its own status.
`IndexStatus` describes the index. `EmbeddingStartupState` describes the model and the
start of the embedding service.

| Status    | Meaning                                                                                                                                              | Error code                  |
| --------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| Off       | **Index documents** is off.                                                                                                                          | `library:indexing-disabled` |
| Preparing | The index is not open yet: Xaga is starting, indexing was just turned on, an upgrade or rebuild is replacing it, or the read-only choice is pending. | `index:preparing`           |
| Not built | No index exists, and none can be built until the search model is installed or the library is open with write access.                                 | `index:not-built`           |
| Ready     | The index is open.                                                                                                                                   | The read's own error        |
| Failed    | An index exists but could not be opened. The cause is logged.                                                                                        | `index:unavailable`         |

The status is derived when it is read, from the indexing setting, the upgrade and rebuild
states, and `AppState::embeddings_read`, which holds either the open handle or why there
is none. `publish_status` sends `index:status-changed` when the derived value changes, so
code that changes one of those inputs calls it. A read that fails while the index is Ready
returns its own error and does not change the status. No status change deletes or
recreates an index.

### Unfinished builds

While a first build or a rebuild is unfinished, Ready also names the missing part: rows,
which lists and counts need, or vectors, which Text Search, related items, and Topic
membership need. [Unfinished builds](crash_consistency.md#unfinished-builds) describes how
this survives quitting. Routine startup recovery is not reported. A read-only window does
not report a build that another process is running.

## Without the search model

The model is needed only to embed new text: for Text Search, and to check a Topic being
written against similar Topics. With write access, the embedding service normally opens the
index. When the model is missing or cannot be loaded, or the service cannot start, startup
opens the index for reading instead. Lists, counts, Sites, Tags, the library filter,
related items, and Topic membership then work. Changes saved in the meantime reach the
index after the model loads.

## Without the index

- With **Index documents** off, **All Items** and Feeds read the library files.
- In every other status, a command that needs the index returns that status's error. It
  never returns an empty list or zero instead.
- Feeds and Topics are still listed, because their files name them. `countPending` marks
  their counts as unknown.
- Refreshing, adding, importing, exporting, and editing Feeds work in every status.
- The UI uses `useIndexStatus` for the features that the index serves, and
  `useEmbeddingStartupState` for Text Search.
