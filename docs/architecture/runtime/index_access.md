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

`IndexRead::read` is the only access to the open index. The command passes its whole read
as a closure, which runs on the latest saved version, and [once more](#failed-reads) if it
failed and that version was replaced.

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

A handle can be used from several tasks at once. Each query keeps the version it started
with, and a refresh moves the handle and its clones forward, never back. The app therefore
shares the service's handle instead of opening one for each read, which was
[no faster](design_scale.md#reads-while-the-index-changes).

Compaction replaces small files, but keeps the replaced ones until the next compaction. It
deletes only the versions from before the previous compaction, or from before the index was
opened for writing if it is the first. A query therefore finishes when one compaction runs
during it, in any Xaga process. One that is still running when a second compaction finishes
can fail with a LanceDB “Not found” error. The command then [reads again](#failed-reads).

Until the next compaction, the index also takes the disk space of the replaced files, and
they still hold the text of deleted items.

## Failed reads

A failed read is an error only if the index cannot answer from its latest version.
`EmbeddingsDb::read_latest` decides this by comparing versions, not by the text of the
error:

| When the read fails                                       | Result                                                     |
| --------------------------------------------------------- | ---------------------------------------------------------- |
| A newer version was saved after the read started          | It runs once more from the latest version.                 |
| Its version is still the latest, or the second read fails | The command returns the error, or marks counts as unknown. |

The closure builds its whole result from the handle it receives, so the second run uses the
same filter and options and keeps nothing from the first. The view keeps its loading state
meanwhile, and only the log records the repeat. This applies at launch, later in a session,
and in a read-only window while another Xaga process maintains the index.

Any saved change makes a newer version, so a read that failed for another reason may also
run again. That costs one read and returns the same error.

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
code that changes one of those inputs calls it. A [failed read](#failed-reads) while the
index is Ready returns its own error and does not change the status. No status change
deletes or recreates an index.

### Unfinished builds

While a first build or a rebuild is unfinished, Ready also names the missing part: rows,
which lists and counts need, or vectors, which Text Search, related items, and Topic
matches need. [Unfinished builds](crash_consistency.md#unfinished-builds) describes how
this survives quitting. Routine startup recovery is not reported. A read-only window does
not report a build that another process is running.

## Without the search model

The model is needed only to embed new text: for Text Search, and to check a Topic being
written against similar Topics. With write access, the embedding service normally opens the
index. When the model is missing or cannot be loaded, or the service cannot start, startup
opens the index for reading instead. Lists, counts, Sites, Tags, the library filter,
related items, and Topic matches then work. Changes saved in the meantime reach the
index after the model loads.

## Without the index

- With **Index documents** off, **All Items**, **Imported** and Feeds read the library files.
- History lists read the library files in every status. Under Unread, an index that has
  every row only [spares them the other
  files](../interface/list_view.md#reading-history-collections).
- In every other status, a command that needs the index returns that status's error. It
  never returns an empty list or zero instead.
- Feeds and Topics are still listed, because their files name them. `countPending` marks
  their counts as unknown. A [failed read](#failed-reads) of the counts also leaves them
  unknown and does not fail the list.
- Without the index, the Feed list parses every Feed file. With it, the list parses only
  the [files that changed](../library/library_layout.md#data-ownership-and-derived-indexes)
  since they were indexed.
- Refreshing, adding, importing, exporting, and editing Feeds work in every status.
- The UI uses `useIndexStatus` for the features that the index serves, and
  `useEmbeddingStartupState` for Text Search.

## What the UI shows

`useIndexProblem` turns the status into what a view must explain, given the part of the
index that it needs. All Items, Imported, Feeds, Sites, Tags, and Smart Folders need rows. Topics,
Smart Folders with a Topic criterion, Text Search, and the Inspector's Topics and related
items also need vectors. History, Trash, and an article's items need neither.

| Problem                         | View                                                                                    |
| ------------------------------- | --------------------------------------------------------------------------------------- |
| Preparing, Not built, or Failed | `IndexNotice` explains it. The view sends no read, and loads when the index is ready.   |
| Incomplete                      | `IndexNotice` above the available results. The view reads again when its part is built. |
| A read failed while Ready       | `ReadErrorNotice` with **Retry**, above the results that the view already showed.       |

- A view never says that it is empty while the index cannot be used or its read failed. It
  keeps only results of the same list.
- The sidebar shows one note for counts and the library filter, except while the index is
  Preparing. The **Sites** section has its own notice, because only the index lists Sites.
- At startup, the status at the bottom of the sidebar and the restored list or the first
  list's progress take the place of the notice in the list. A restored list without rows
  shows the message of an empty list while it is checked, because the list was empty when
  Xaga last displayed it.
- A Failed index has one notification, in the place of the search model's. It replaces the
  message that the model could not start, because Text Search cannot start without the
  index. A model that can be downloaded keeps its own notification, which has the action.
- Reads that no user action started report failures through `useIndexReadErrors`. Failures
  share one notification, and a read that was refused because of the status has none.
