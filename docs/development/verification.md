# Xaga verification workflow

See the [repository instructions](../../AGENTS.md) and use `package.json`,
the development documentation, and `.github/workflows/release-pipeline.yml`
to identify the commands for the affected part of Xaga.

## Completion gate

Review affected Xaga architecture and development docs, the User Guide, and
training. Run the [Xaga formatting checks](../conventions/code/formatting.md).
For prose-only changes, the documentation review and formatting checks
complete the gate. Skip compilation, behavioral tests, and
`npm run verify:completion` for those changes.

Use `npm run verify:completion` when the work requires Xaga's full suite.
It runs lint with warnings rejected, repository formatting, TypeScript,
reader CSP verification, Rust formatting, browser tests, all-target workspace
compilation, headless tests, and native tests. Rust compiler and documentation
warnings are errors. The command stops at the first failure and requires the
documented macOS desktop test environment.

Apply the relevant native smoke procedures and check
[Xaga's API boundaries](../conventions/code/visibility.md#operating-checklist).

## Design-scale benchmarks

Select the benchmark that covers the affected behavior. The
[design-scale architecture](../architecture/runtime/design_scale.md) records the target,
fixture assumptions, results, and limits on extrapolation.

```sh
# File-backed browsing with indexing off
cargo test --locked -p xaga-core --lib file_backed_browsing_at_design_scale -- --ignored --nocapture

# Article color queries
cargo test -p xaga-core -p xaga-cli --lib --bins --locked color_queries_at_design_scale -- --ignored --nocapture

# Tag upgrade scaling point
XAGA_TAG_SCALE_ROWS=65536 cargo test --workspace --lib --bins --locked tag_upgrade_scaling_point -- --ignored --nocapture

# Tag browsing scaling curve
cargo test --workspace --lib --bins --locked tag_browsing_scaling_curve -- --ignored --nocapture

# Tag rename scaling curve
cargo test --workspace --lib --bins --locked tag_rename_scaling_curve -- --ignored --nocapture

# Tag merge at design scale
cargo test -p xaga-core --lib tag_merge_at_design_scale --locked -- --ignored --nocapture

# Mark All Read (needs an installed embedding model)
cargo test --release -p xaga-core --lib --locked mark_all_read_at_design_scale -- --ignored --nocapture

# Add Feed (needs an installed embedding model)
cargo test --release -p xaga-core --lib --locked add_feed_at_design_scale -- --ignored --nocapture

# Time of each stage of an index rebuild (needs an installed embedding model)
for articles in 250 1000 4000; do
  XAGA_REBUILD_ARTICLES=$articles cargo test --release --locked -p xaga-core --lib index_rebuild_at_design_scale -- --ignored --nocapture
done
XAGA_REBUILD_ROWS_ONLY=1 XAGA_REBUILD_ARTICLES=100000 cargo test --release --locked -p xaga-core --lib index_rebuild_at_design_scale -- --ignored --nocapture

# Fresh recovery: write source files, read them, then insert rows in batches
export XAGA_BULK_DIR="$(mktemp -d)"
XAGA_BULK_STEP=build XAGA_BULK_ARTICLES=20000 cargo test --release --locked -p xaga-core --lib bulk_insert_at_design_scale -- --ignored --nocapture
XAGA_BULK_STEP=read XAGA_BULK_READ=blocking XAGA_BULK_CONCURRENCY=4 cargo test --release --locked -p xaga-core --lib bulk_insert_at_design_scale -- --ignored --nocapture
XAGA_BULK_STEP=write XAGA_BULK_ARTICLES=2000000 XAGA_BULK_BYTES=200 XAGA_BULK_BATCH=4096 XAGA_BULK_PROBE=1 cargo test --release --locked -p xaga-core --lib bulk_insert_at_design_scale -- --ignored --nocapture

# Annotation tag scaling, with the sidebar Tag and All Items counts
cargo test --release --locked -p xaga-core --lib annotation_tag_scaling -- --ignored --nocapture

# History counts (XAGA_HISTORY_ARTICLES sets the number of visited articles)
cargo test --release --locked -p xaga-core --lib history_counts_at_design_scale -- --ignored --nocapture

# Unread articles in History: build fixtures, measure what Xaga does (count-unread and
# list-unread), then the other ways to find them
export XAGA_HISTORY_UNREAD_DIR="$(mktemp -d)"
for step in build-index build-history count-unread list-unread ids stream lookup column count list list-among column-writes; do
  XAGA_HISTORY_UNREAD_STEP=$step cargo test --release --locked -p xaga-core --lib history_unread_at_design_scale -- --ignored --nocapture
done

# Smart Folder counts (two million LanceDB rows; XAGA_SMART_FOLDER_ENTRIES sets a smaller multiple of 20)
cargo test --locked -p xaga-core --lib saved_count_at_design_scale -- --ignored --nocapture

# Feed, Topic and embedding status counts: build 4 GB of fixtures, then measure each read
export XAGA_COUNT_DIR="$(mktemp -d)"
for step in build refresh status unread-ids saved-ids state-ids feed-files feed-list feed-list-parsed feed-rows feed-list-files feed-scan-counts topic-counts; do
  XAGA_COUNT_STEP=$step cargo test --release --locked -p xaga-core --lib collection_counts_at_design_scale -- --ignored --nocapture
done

# Reads while the index changes: measure a copy of the count fixture, because each run changes it
export XAGA_READ_HANDLE_DIR="$(mktemp -d)/library"
cp -cR "$XAGA_COUNT_DIR" "$XAGA_READ_HANDLE_DIR"
cargo test --release --locked -p xaga-core --lib read_handle_at_design_scale -- --ignored --nocapture

# Recovery metadata read: build a table, then measure each read in its own process
export XAGA_RECOVERY_META_DIR="$(mktemp -d)" XAGA_RECOVERY_META_ROWS=100000
for step in build all projected without-presence production; do
  XAGA_RECOVERY_META_STEP=$step cargo test --release --locked -p xaga-core --lib recovery_metadata_at_design_scale -- --ignored --nocapture
done

# Recovery metadata read: time the reads in turn on the same table
XAGA_RECOVERY_META_STEP=pairs XAGA_RECOVERY_META_PAIRS=30 cargo test --release --locked -p xaga-core --lib recovery_metadata_at_design_scale -- --ignored --nocapture

# Fresh recovery memory: write the library files, then measure each step in its own process
export XAGA_REINDEX_DIR="$(mktemp -d)" XAGA_REINDEX_ENTRIES=100000 XAGA_REINDEX_FEEDS=1000
for step in build walk rows vectors; do
  XAGA_REINDEX_STEP=$step cargo test --release --locked -p xaga-core --lib fresh_recovery_memory_at_design_scale -- --ignored --nocapture
done

# Time of a recovery that changes nothing, with the same files
XAGA_REINDEX_STEP=unchanged cargo test --release --locked -p xaga-core --lib fresh_recovery_memory_at_design_scale -- --ignored --nocapture
```

The fresh recovery benchmark stops when it passes `XAGA_REINDEX_BUDGET_MIB`, 2,048 by default.
Set it from the memory that is available. `XAGA_REINDEX_BYTES` sets the text in each article,
and `XAGA_REINDEX_VECTORS` the vectors that the `vectors` step writes. That step needs the
index that `rows` leaves.

The count benchmark accepts more steps, listed in
`crates/xaga-core/src/embeddings/db/count_scaling.rs`. `XAGA_COUNT_ROWS`, `XAGA_COUNT_FEEDS`,
`XAGA_COUNT_TOPICS`, `XAGA_COUNT_CONTENT` and `XAGA_COUNT_VECTORS=0` change the fixture, and
`XAGA_COUNT_COLLECTIONS` sets how many Feeds or Topics `feed-queries` and `topic-queries`
count. For peak memory, run the emitted test executable under `/usr/bin/time -l`.

`XAGA_READ_HANDLE_READERS` sets the number of readers, `XAGA_READ_HANDLE_SEPARATE=1` gives each
its own connection, `XAGA_READ_HANDLE_WRITES=0` leaves out the writer, and
`XAGA_READ_HANDLE_SECONDS` sets the length of the run.

The unread History benchmark uses one million unread and 100,000 visited articles.
`XAGA_HISTORY_UNREAD_IN_20` sets how many of every 20 articles are unread, from 0 to 19,
and `XAGA_HISTORY_UNREAD_VISITED` sets the number visited. Build a fixture for each value.
`XAGA_HISTORY_UNREAD_BATCH` and `XAGA_HISTORY_UNREAD_PARALLEL` change the lookups, and
`XAGA_HISTORY_UNREAD_ROUNDS` the number of rounds. Run `column-writes` last, because it
changes the index.

For the tag upgrade curve, run the scaling point with `XAGA_TAG_SCALE_ROWS`
set to 2048, 4096, 8192, 16384, 32768, 65536, and 131072. To measure peak memory
separately from compilation, run the emitted `xaga_cli` test executable under
`/usr/bin/time -l` with `tag_upgrade_scaling_point --ignored --nocapture` and the
same environment variable.

## Read-state propagation benchmark

The backend probe uses a temporary library, an installed embedding model, and
synthetic index rows. Run it with the queue idle and then under the benchmark's
Regular embedding and Interactive burst workloads:

```sh
XAGA_BURST_ROWS=2000000 cargo test --locked -p xaga-core --lib interactive_burst_responsiveness -- --ignored --nocapture
```

Join `probe`, `state_dispatch`, `state_commit`, and `counts` by entry ID. The
timestamps come from one monotonic clock. Subtract enqueue from dispatch for
queue wait, dispatch from commit for the index update, and commit from receipt
for backend notification delivery. The count sample includes the index reload
and All Entities count queries. The late-burst probe polls the index and
reports visibility at its polling resolution.

`npm run test:gui` runs the native smoke probe, which needs the embedding model installed.
To run it alone in a macOS desktop session, start Vite on port 1422 and run:

```sh
XAGA_TEST_INTERACTIVE_READ_STATE_WEBVIEW=1 cargo test --locked -p xaga --test interactive_read_state_webview
```

The fixture uses one synthetic entry and the production All Entities count
provider and unread badge. It reports command return, event receipt, event
delivery bounds from a native clock sample, count IPC time, and count DOM
commit. Event receipt updates a fixture output. Measure the actual entry list
separately to include its render time.

## Native shutdown verification

`cargo test -p xaga --test window_shutdown --locked` runs the production
main-window close and Quit handlers in isolated native child processes. It holds
startup open while a write is pending, repeats close and Quit, verifies the saved
article, and checks that a restarted successor acquires the library lock.
The fixture keeps a command's writer handle alive through close, Quit, and
restart.
Each normal shutdown must delete the run's log.
Read-only close must leave the fixture directory untouched. The test uses blank
webviews and temporary libraries, without opening account settings or user data.
It is included in `npm run test:gui` and requires a macOS desktop session.

`website_data_webview` creates website stores under disposable app identities, bundled
and unbundled, and checks that clearing and the next launch remove them. It is included
in the native suite and never opens Xaga's own website data.

`hidden_window_activation` checks that cleaning a Feed, loading an article in a hidden
window, and processing an article do not bring Xaga to the front, and that a visible
article window does. macOS lets an app take the front from the app that launched it, and
refuses most other requests. The test puts that app in front, so run it from a terminal in
a desktop app, such as Terminal or VS Code. It is included in the native suite and needs a
built frontend:

```sh
npm run ui:build
cargo test -p xaga --features tauri/custom-protocol --test hidden_window_activation --locked
```

`full_screen_buttons` checks that the window buttons keep their positions in a window, in
full screen after the content view redraws and AppKit resets the window's own buttons, and
after leaving full screen. It uses a blank webview, without opening account settings or
user data. It takes over the screen for about 15 seconds, and is included in the native
suite:

```sh
cargo test -p xaga --test full_screen_buttons --locked
```

`app_menus_theme` exercises the production menu builder and theme event routing,
checks native theme checkmarks, and applies shared theme helpers to existing and
new fixture windows without reading or writing account settings. It is included
in the native suite. It verifies native coordination; frontend theme rendering
is covered separately by UI and browser checks.
