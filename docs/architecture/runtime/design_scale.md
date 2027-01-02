# Design Scale

**Evaluate performance at the declared design target, including bulk operations. Record unverified assumptions and their code locations. Do not silently decide their severity or priority.**

## The declared target

- Expected intake: ~240–360K entries/year.
- Design target: ~4× expected (activity ×2, merger ×2) — a multi-million-entry corpus.

Use the design target, rather than expected intake alone, when choosing and evaluating implementations.

## What the target changes

- **Performance analysis runs at the design target.** Costs that round to zero at the average do not at the target (a full-corpus embed takes hours; an unbounded in-memory queue of content-carrying jobs reaches tens of GB at the million scale).
- **Record unverified choices.** Identify the assumption and its code location, such as an unmeasured batch size or sequential read loop. Leave severity and scheduling for an explicit decision instead of silently accepting or changing the choice.

See [Design-scale benchmarks](../../development/verification.md#design-scale-benchmarks)
for reproduction commands.

## File-backed browsing with indexing off

One debug run on an Apple M1 Max with macOS 27.2.1 listed two million saved
Entry files in 287.6 seconds and serialized the result into 269.8 MB of JSON
in 10.3 seconds. The same run read a Feed's Atom membership and resolved its
10,000 saved articles in 1.8 seconds. Neither path created a LanceDB index.

Each synthetic article had a short body and basic frontmatter. The run reused
files created for an earlier scan. The times cover the Rust read paths and
serialization. Webview transfer, client filtering, and rendering were outside
the measurement.

A debug run on the same hardware and macOS version used two million freshly
created Entry files, each with the same registered tag. Listing with the tag ID
lookups took 312.93 seconds. JSON serialization produced 341,777,781 bytes in
14.59 seconds. Resolving 10,000 Feed memberships read and resolved the tags in
2.03 seconds. The benchmark asserted that the Feed Entries carried tag IDs.
Fixture creation took 302.82 seconds outside those intervals. The earlier run
reused untagged fixture files, so the timing difference does not isolate lookup
cost from fixture differences.

## Feed conversion during recovery

The measured implementation called `discover_feeds` with empty unread and
bookmark ID sets. The shared `atom_to_feed` selected a link, normalized and
hashed its URL, and collected an ID for every stored membership. It then scanned
the IDs for both counts. Recovery always received an unread count of zero,
and the computed bookmark count was discarded.
[Recovery](../../../crates/xaga-core/src/recovery/embeddings.rs) ·
[Discovery](../../../crates/xaga-core/src/persistence/feeds.rs) ·
[Atom conversion](../../../crates/xaga-core/src/atom.rs)

The measurement used a debug Rust build on an Apple M1 Max running macOS
27.2.1. Each synthetic library contains two million Atom entry memberships.
Feed counts and membership distributions are fixture assumptions. Each Atom
document has a local ID, self link, and subtitle. Each entry has a title,
timestamp, ID, and alternate HTTPS link with a `www.` host, query, and
fragment. The harness builds XML outside the timed intervals, calls the
production parser once per document, and times the production conversion.
A second conversion pass times ID construction, both empty-set scans, and
vector cleanup separately. The measurements exclude filesystem I/O, Atom
destruction, favorite lookup, database work, and embedding. They are single runs
and do not establish release-build or end-to-end recovery latency.

| Feed layout                 | XML parse (s) | Production conversion (s) | Build IDs (s) | Scan both sets (s) | Drop IDs (s) |
| --------------------------- | ------------: | ------------------------: | ------------: | -----------------: | -----------: |
| 200 × 10,000                |        97.579 |                    36.307 |        37.027 |              0.040 |        0.035 |
| 1,000 × 2,000               |       123.128 |                    47.056 |        46.625 |              0.062 |        0.032 |
| 499 × 2,000 + 1 × 1,002,000 |        88.613 |                    33.120 |        32.854 |              0.035 |        0.027 |

Conversion accounted for about 27–28% of the combined parse and conversion
time. Building the ID list accounted for almost all of the measured conversion
cost. The separately timed ID pass can take longer than the production
conversion because the measurements come from separate executions.

Recovery and the feed embedding pipeline need the local ID, title, summary,
and favorite state to reconcile rows. The row projection also uses the feed URL as
its source. Counts and members from the `Feed` value do not contribute to the row.
Favorite state comes from the library favorites store. Since 0.18, recovery also compares
Feed timestamps. The projected date lookup and index writes for Feeds without
publisher dates are outside the measurements above and have not been measured at
the design target. See [Feed timestamps](feed_refresh.md#feed-timestamps).
[Pipeline](../../../crates/xaga-core/src/embeddings/pipeline.rs) ·
[Row projection](../../../crates/xaga-core/src/embeddings/row.rs)

The options considered below could reuse the parsed Atom document and the
discovery outcome. Normal discovery reads and parses each file once. The existing
identity-repair path may reread a legacy file whose local ID needs stamping.
[Atom walk](../../../crates/xaga-core/src/persistence/walk.rs)

| Option considered                         | Implementation and maintenance trade-off                                                                                                                                                                                                                                                                  |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Recovery-specific projection              | Makes the fields recovery consumes explicit. Reuse the Atom walk and share field extraction, or the recovery and listing paths can diverge on local IDs, self links, summaries, and favorite projection.                                                                                                  |
| Shared conversion with conditional counts | Keeps field extraction and discovery shared. A fast path for two empty sets preserves the result at every caller and needs no new API. An explicit projection mode would express recovery intent but adds an option callers must select. Both retain the broad `Feed` result unless its type changes too. |
| Retain the current conversion             | Requires no API or code changes. The link selection, URL normalization, hashing, and temporary ID allocations continue to scale with total stored memberships.                                                                                                                                            |

Feed discovery now shares the Atom walk, metadata conversion, and favorite projection.
The feed list supplies a visitor that counts unread entries directly from each
parsed feed. Recovery omits the visitor. Favorite state comes from the same
`favorites.yaml` lookup for both callers. The timings above describe the baseline
before this change.

## Article color query measurement

On 2026-10-31, the `color_queries_at_design_scale` Rust test passed on macOS
ARM64 with LanceDB 0.33.0 / lance-index 9.0.0 in a debug build.

The isolated synthetic cache contains two million rows: 1.8 million Entries and
200,000 annotations. Initially 257,143 Entries are Blue; the rest are unmarked.
Vectors are null; the fixture measures scalar query behavior, not embedding or
nearest-neighbor performance. Load took 15.1 seconds and scalar-index creation
21.7 seconds. Each query projects the actual summary columns and materializes
all matching Arrow batches, after inspecting its plan. The query timings below
exclude UI rendering, domain-object mapping, and sorting.

| State           | Blue Entries (ms) | Marked Entries (ms) | Saved items (ms) |
| --------------- | ----------------: | ------------------: | ---------------: |
| Initial         |             3,320 |               3,273 |            4,892 |
| Assign Green    |             3,271 |               3,275 |            4,872 |
| Recolor to Blue |             3,268 |               3,279 |            4,882 |
| Remove color    |             3,268 |               3,275 |            4,974 |

Every plan used `ScalarIndexQuery` with bitmap indexes on kind and color.
Equality combined both indexes with AND. Marked membership used indexed empty
color equality followed by NOT and kind equality. Saved used that intersection
OR the indexed annotation-kind predicate. This remained true after each mutation
without rebuilding the indexes. All result counts matched the mutations:
257,143–257,144 matching Entries and 457,143–457,144 Saved items.

The three individual cache mutations took 24, 16, and 16 milliseconds. Indexed
selection does not eliminate the cost of returning hundreds of thousands of
summaries: the current unbounded list result still takes seconds to materialize
at this fixture's selectivity. These measurements do not establish release-build
latency, cold-cache latency, rendering cost, or performance on other hardware.

## Tag migration scaling

Measured on 2026-11-01 on macOS Darwin 27 ARM64, with the debug Rust test build,
LanceDB 0.33.0 and lance 9.0.0. Each point runs in a separate process with a fresh
synthetic 0.13 library: one regular 307-byte article file per Entry, a populated
cache with dense 384-value Float32 vectors, one Topic reference per row, and
`Research`/`RESEARCH` labels resolving to one definition. Files are independent
copies, not hard links. No embedding model runs during conversion.

The measured interval is `upgrade_library`, excluding fixture creation and
post-conversion verification. OS peak physical footprint includes the entire test
process, including setup and verification. Cache commits include scalar-index and
compaction maintenance as well as assignment updates.

| Entries | Migration (s) | Peak footprint (MiB) | Cache commits |
| ------: | ------------: | -------------------: | ------------: |
|   2,048 |         0.624 |                 44.2 |            12 |
|   4,096 |         1.253 |                 75.5 |            14 |
|   8,192 |         2.756 |                167.0 |            18 |
|  16,384 |         5.939 |                335.9 |            26 |
|  32,768 |        14.509 |                395.4 |            42 |
|  65,536 |        43.235 |                628.1 |            76 |
| 131,072 |       239.747 |                859.5 |           141 |

Every point verified assignment IDs/counts, retained checksum and Topic references,
reading/color state, sampled source bytes and the reported unchanged-file count,
completed library version, and stable
IDs on a completed-upgrade retry. The populated-vector and unrelated-column
preservation tests also cover interrupted upgrades and different assignment sets
across a 1,024-row batch boundary.

The 128k point exercises the periodic maintenance trigger at 102,400 files. Its
elapsed time is 5.55 times the 64k point, so the measurements do not support a
single constant cost per Entry across the tested range.

Two extrapolation scenarios, both anchored to the measured 131,072-Entry point:

- Constant throughput: `t(N) = 239.747 × (N / 131072)` seconds.
- Continued empirical growth: `t(N) = 239.747 × (N / 131072)^1.370394` seconds.
  The exponent is the least-squares slope of log elapsed time against log Entry
  count across all seven points; anchoring it to the largest point avoids treating
  the fit's underestimate at that point as observed performance.

| Target Entries | Constant-throughput scenario | Empirical-growth scenario |
| -------------: | ---------------------------: | ------------------------: |
|      1,000,000 |                     30.5 min |                  64.7 min |
|      2,000,000 |                     61.0 min |                 167.3 min |

These are modeled scenarios, not measured runtimes, confidence bounds, or latency
commitments. Only one periodic maintenance cycle is observed in the curve. More
cycles, larger articles, cold filesystem reads, additional annotations/columns,
and different tag-set populations can change the growth. The measured memory
curve does not establish a hard memory ceiling at one or two million Entries.
The converter's own retained pending work is batch-bounded; Lance's cache/index
and compaction allocations contribute to process memory separately.

The separate `tag_registry_snapshot_costs` benchmark used 10,000 definitions
(651,207 serialized bytes). Write took 127 ms; reading and building the lookup map
153 ms; two million name resolutions 2,589 ms. OS maximum RSS was 38,944,768 bytes
and peak physical footprint 27,067,040 bytes. This measures registry work separately
from corpus conversion, not a requirement for that many definitions in a library.

## Tag query scaling

Tag browsing uses a LabelList index for `array_has_all(tags, selectedIds)`,
intersected with the Entry-kind and unread bitmap indexes. An explained unread
query includes `ScalarIndexQuery` with `tags_idx(LabelList)`, `kind_idx(Bitmap)`,
and `is_unread_idx(Bitmap)`. The list query projects summaries, excluding vectors
and content. Counts use `count_rows` directly.

A bounded local debug-build measurement added 2k–64k synthetic Entry rows to one
cache, optimizing indexes at each point. Every row carried one tag, 1% carried
both selected tags, and 0.5% were unread. Times are single runs, not latency
percentiles; the first point includes cold query overhead. `build/index` includes
that point's added rows and index creation/catch-up. Sparse list reads return the
1% intersection; dense reads return every Entry with no tags selected.

| Total Entries | Build/index (ms) | Unread count (ms) | Sparse list (ms) | Dense list (ms) |
| ------------: | ---------------: | ----------------: | ---------------: | --------------: |
|         2,000 |              225 |              11.8 |             10.1 |            13.1 |
|         4,000 |               97 |               4.3 |              7.9 |            20.6 |
|         8,000 |              146 |               5.0 |             12.2 |            37.7 |
|        16,000 |              213 |               5.1 |             16.8 |            69.9 |
|        32,000 |              320 |               5.0 |             25.0 |           133.5 |
|        64,000 |              600 |               6.5 |             42.4 |           262.5 |

Scaling the 64k per-row list costs linearly gives roughly 0.7–1.3 seconds for a
1% intersection at 1–2 million Entries, and 4.1–8.2 seconds for returning every
Entry. These are core-query estimates, excluding IPC serialization and frontend
allocation/filtering/sorting. Count times showed no comparable linear growth in
this range; that does not establish a latency bound at two million rows. Tag
cardinality, result density, real summary sizes, index freshness, and storage
conditions affect the estimates. This fixture uses two tag values and does not
measure high-cardinality indexes.

The existing list API returns the entire matching result; virtualization bounds
rendered rows, not query payload or client memory. Broad or empty tag selections
at the design target therefore retain that list architecture's output-volume
cost. The LabelList index avoids scanning all tag lists for selective queries;
it does not remove the cost of returning millions of matching summaries.

Collection list queries carry direct tag IDs with article and annotation summaries.
Summary payload size grows with the number of assignments on the returned rows.

## Tag rename scaling

Rename queries indexed tag UUID assignments and fetches only candidate Entry IDs,
ordered by ID, in batches of at most 1,024. It opens only those files during the
prompt phase. The persisted pending list precedes writes; the existing `after`
field advances only after that batch succeeds. Four tag workers may submit up to
eight file rewrites each, within the writer's global eight-lane execution cap.
Registry and Markdown inputs retain their 12 MiB limits; parsing and patching
allocate additional copies. No corpus-wide file/ID list is retained.

A local debug-build regression curve used four affected files in each library,
10,002 definitions, small Markdown files, and fully indexed Entry summaries.
Timing includes opening the read table, querying candidates, checkpoints, four
file rewrites, completion checkpointing, and alias retirement. Fixture/index creation and
the initial registry rename request are excluded. Native notification delivery
and UI rendering are also excluded.

| Library Entries | Affected files | Rename completion (seconds) |
| --------------: | -------------: | --------------------------: |
|           2,000 |              4 |                       1.261 |
|           4,000 |              4 |                       1.265 |
|           8,000 |              4 |                       1.259 |

The prompt cost in this fixture stayed flat as unrelated files increased. This
replaces the earlier full-library rename scan and its corpus-linear timing
estimates. These are bounded-fixture measurements, not a latency guarantee at
two million rows; index freshness, registry size, cache/storage conditions, and
candidate count affect cost. Popular tags still require rewriting all affected
files, in bounded batches.

Rename finishes after its indexed batches commit. It does not add a source scan
to verify completeness. Files missing from the index retain their old spelling;
later recovery/discovery may register that name as a separate tag. There is no
post-rename cleanup status or restart requirement for another rename.

## Tag deletion scaling

Deletion uses the same bounded indexed candidate query as rename, with at most
1,024 Entry IDs per batch and eight concurrent source-file patches. It then
removes the UUID with one partial-column cache update for that batch. Source
reads are limited to indexed candidates, persisted pending IDs, and queued
article/assignment work that encounters an active deleting identity. Unrelated
source files are not scanned to prove completion.

For a tag assigned to every Entry in a two-million-Entry library, an uninterrupted
indexed pass requires 1,954 batches, plus completion. Application-held candidate
and checkpoint lists remain bounded independently of that population; registry
parsing, Markdown copies, and the query engine have additional memory costs.
Each batch performs four serialized registry checkpoints, file work, and one
cache update. Live continuations yield between service turns; recovery maintains
the cache every 100 batches. Sparse tags avoid corpus-wide source reads, but query
and cache-update costs still depend on index/storage conditions. No deletion
latency or whole-process memory bound at two million Entries has been measured.

The bounded regression fixture uses 1,032 indexed candidates, including missing
files and an unrelated-label false positive. The first step removes exactly
1,024 cached assignments; the next pass handles the remaining eight. Separate
fixtures cover pending-file replay after a cache reset, failed batches, and
post-retirement discovery of missed labels. These establish batch and recovery
behavior, rather than a production-scale timing claim.

## Tag merge scaling

Merge selects the union of both participating IDs, projecting only Entry IDs in
ordered batches of at most 1,024. It persists both phase checkpoints, patches up
to eight source files concurrently, and updates only losing-ID cache assignments.
Two idempotent partial-column updates handle rows with and without an existing
survivor assignment. Candidate/checkpoint lists stay bounded; query-engine memory,
registry parsing, and Markdown copies add separate costs. Live batches retain
Interactive priority and yield between service turns; existing service compaction
intervals apply. Recovery maintains the cache every 100 batches.

On 2026-11-03, `tag_merge_at_design_scale` passed on macOS ARM64 with LanceDB
0.33.0 / Lance 9.0.0 in a debug build. The temporary synthetic cache held two
million Entries: one million source-only, 500,000 destination-only, and 500,000
carrying both. Vectors were null. Only the first 3,072 Entries had small Markdown
source fixtures; the test measured three real 1,024-file batches, not full-corpus
completion. Cache construction and index maintenance took 118.191 seconds.

| Operation                                |  Elapsed |
| ---------------------------------------- | -------: |
| Count populations and persist acceptance |    39 ms |
| First 1,024-Entry batch                  | 7,277 ms |
| Second 1,024-Entry batch                 | 8,744 ms |
| Third 1,024-Entry batch                  | 7,640 ms |

The source ID survived its larger population while all rewritten labels became
the destination name. Each batch removed exactly 512 losing-ID assignments,
including dual-tag rows, and retained the survivor assignment. The test also
checked rewritten source-only and dual-tag files. Timings include query,
checkpoints, source patches, and cache updates; they exclude native event delivery
and rendering. Other build/test processes ran concurrently. These are single-run
observations, not latency percentiles, whole-process memory bounds, or a measured
completion time for two million source files. Larger Markdown documents, registry
size, index freshness, and storage conditions affect cost. A live batch occupies
the indexing consumer until it yields, so the measured seconds per batch also
identify a possible wait for subsequent queued cache work.

## Annotation tag scaling (0.16)

The `annotation_tag_scaling` fixture creates an isolated two-million-row cache: 1.8 million Entries and 200,000
Annotations. The selected two-tag intersection contains 20,000 articles and
1,024 annotations sharing one parent. The explained mixed query uses the kind
bitmap and tag LabelList indexes and projects summaries without vectors or content.

One development-machine run measured:

| Operation                                                    |      Time |
| ------------------------------------------------------------ | --------: |
| Build and index 2,000,000 rows in 25,000-row batches         | 47,144 ms |
| Return and sort 21,024 mixed summaries                       | 10,499 ms |
| Count 10,000 matching unread Entries                         |    305 ms |
| Find the shared parent from 1,024 matching annotations       |    273 ms |
| Rewrite matching labels in that 1,024-annotation source file |    672 ms |
| Convert the shared parent's cached assignments               |  5,533 ms |

Other verification suites ran on the same host during this measurement. These
numbers describe that run; they are not isolated latency guarantees. Candidate
queries read at most 1,024 Entry IDs and 1,024 Annotation references and retain
at most 1,024 distinct parent IDs. Source patches serialize per parent, with up
to eight parents in flight. The parent document and its annotations still have
to fit the existing bounded Markdown parser and read limits.

The measurement verifies indexed intersections, Entry-only unread counting, and
one source patch for many annotations in a file. It does not establish the cost
of a full-corpus transition, a hard process-memory ceiling, or latency under
other storage, fragmentation, registry, document-size, or concurrent-work loads.
Broad selections retain the existing cost of returning complete summary arrays.

## Smart Folder favorite counts

Each count evaluates its folder in LanceDB
(`crates/xaga-core/src/smart_folders.rs`, `evaluate`), and
`src/providers/SmartFoldersProvider.tsx` repeats that for every folder after the
notifications it observes. Without Topic criteria, a count request is two LanceDB
row counts, one for unread and one for Saved, and reads no rows.

The `saved_count_at_design_scale` test measures count requests on two million
LanceDB rows, with no saved files and no embedding model: 1.8 million articles, of
which half are unread, a quarter are red and 18,000 carry one Tag, and 200,000
annotations. Loading the rows and building their indexes took 41.9 seconds, outside
the intervals below. Deriving `is_saved` for those rows, as writable startup does
for a table created before it, took 6.4 seconds, and 9.0 seconds with its bitmap
index.

| Criteria         | Unread  | Saved   | Time  |
| ---------------- | ------- | ------- | ----- |
| None             | 900,000 | 816,000 | 61 ms |
| Read status Read | 0       | 316,000 | 61 ms |
| Color red        | 450,000 | 450,000 | 44 ms |
| One Tag          | 0       | 18,000  | 24 ms |

```sh
cargo test --locked -p xaga-core --lib saved_count_at_design_scale -- --ignored --nocapture
```

Each figure is one debug-build run on an Apple M1 Max with macOS 27.2.1. Before
`is_saved`, the Saved LanceDB predicate read the `tags` and `items` lists, and
LanceDB read them row by row for the rows a bitmap index selected: the Read status
and Color requests took 189.3 and 88.3 seconds. Evaluating the saved files instead
took 496.0 seconds without criteria. The result does not establish a release-build
time or the time of a folder with Topic criteria. Topic criteria then ran a vector
query for each Topic; they now match the Topic IDs each row records. A Smart Folder in Favorites is counted one at a time, and each notification
schedules another count of every folder.

In 0.30 the counts use expression filters through the Lance scanner, and the test
adds a folder that matches at least one of two Tags, with a second Tag on another
one in a hundred articles. The figures above predate both changes. The test was
then run at 10,000 to 160,000 rows, not at two million:

| Rows    | None  | Read status Read | Color red | One Tag | Any of two Tags |
| ------- | ----- | ---------------- | --------- | ------- | --------------- |
| 10,000  | 15 ms | 10 ms            | 13 ms     | 12 ms   | 11 ms           |
| 20,000  | 24 ms | 18 ms            | 28 ms     | 24 ms   | 23 ms           |
| 40,000  | 19 ms | 14 ms            | 22 ms     | 17 ms   | 16 ms           |
| 80,000  | 9 ms  | 5 ms             | 6 ms      | 6 ms    | 5 ms            |
| 160,000 | 23 ms | 16 ms            | 21 ms     | 18 ms   | 17 ms           |

```sh
XAGA_SMART_FOLDER_ENTRIES=160000 cargo test --locked -p xaga-core --lib saved_count_at_design_scale -- --ignored --nocapture
```

No count grew with the number of rows, so counts at two million are expected to
stay within the tens of milliseconds measured before; this is an extrapolation,
not a measurement. Any of two Tags took the same time as one Tag. Any Topics, like
the other Topic criteria, was not measured.

Writable startup derives `is_saved` for a table created before it. The
`is_saved_fill_methods` test in commit `b0bc8db2` compared three ways on the same
tables, whose rows carry vectors:

| Rows             | Add the column from an expression | `merge_insert` in 8,192-row batches | Delete and insert in 8,192-row batches |
| ---------------- | --------------------------------: | ----------------------------------: | -------------------------------------: |
| 10,000           |                            0.03 s |                              0.26 s |                                 0.38 s |
| 40,000           |                            0.12 s |                              0.79 s |                                 1.67 s |
| 160,000          |                            0.48 s |                              9.35 s |                                 8.91 s |
| 2 million (est.) |                               6 s |                            2–14 min |                                2–3 min |

Adding the column grew in step with the rows, and its estimate matches the 6.4
seconds measured at two million above. Both batched ways grew faster than the
rows; the estimates span a linear extrapolation and one following the growth from
40,000 to 160,000 rows. Xaga adds the column from the fixed expression
`filter::IS_SAVED_SQL`; see
[LanceDB filters](../security/index_filters.md).

## Recovery metadata read

Recovery builds a map of every index row before it walks the library files
(`crates/xaga-core/src/embeddings/db/queries.rs`, `list_entries_meta`). The map
records only whether a row has a vector. One query reads the metadata columns and a
second finds the IDs of the rows without a vector. Both read the same version of the
table, so a write between them cannot make a row without a vector look embedded.

The `recovery_metadata_at_design_scale` test compares that read with two single
queries that give the same map: one returns every column, as recovery did
before, and one adds `vector IS NOT NULL` to the metadata columns. In the synthetic
table, 89% of rows are Entries, 10% are annotations, and 1% are Feeds and Topics; 2%
of rows have no vector.

Release builds on an Apple M1 Max with macOS 27.2.1 measured these medians. Each
memory sample is the peak physical footprint of its own process. Each time is from 30
rounds that ran the three reads in turn, and includes building the map:

| Rows    | Read           | Memory runs | Peak memory |   Time |
| ------- | -------------- | ----------: | ----------: | -----: |
| 100,000 | Every column   |          10 |     463 MiB |  61 ms |
| 100,000 | One projection |          30 |     300 MiB | 155 ms |
| 100,000 | Two queries    |          10 |     262 MiB |  65 ms |
| 400,000 | Every column   |           5 |   1,479 MiB | 276 ms |
| 400,000 | One projection |           – |           – | 671 ms |
| 400,000 | Two queries    |           5 |     675 MiB | 302 ms |

The memory of the single projection is from an earlier run on the same table. Other
work was running on the machine, and the times of one read varied by up to a factor of
two. In an earlier run at 400,000 rows, two queries were slightly faster than every
column, so the times show no clear difference between those two.

Finding the rows without a vector still reads the vectors, and adds temporary memory:
about 170 MiB at 100,000 rows and 340 MiB at 400,000. Decoding 8,192 rows at a time,
Lance's default, raised the peak of the two queries to 326 MiB and 788 MiB. The scan
therefore decodes 1,024 rows at a time, as LanceDB's own queries do
(`crates/xaga-core/src/embeddings/db/rows.rs`, `SCAN_BATCH_ROWS`).

At two million rows, extrapolation gives a peak of about 6.8 GiB with every column and
2.0–2.8 GiB with two queries. The first figure and the upper end of the second
continue the growth between the two measured sizes. The lower end assumes that
finding the rows without a vector adds no more memory than at 400,000 rows. No size
above 400,000 rows was measured. The figures exclude the rest of recovery, such as
the file walk, and libraries with more tags or annotations on each Entry. The map
itself still grows with the table.

[Design-scale benchmarks](../../development/verification.md#design-scale-benchmarks)
has the commands.

## Sidebar filter counts

The [collection filter](../library/favorites.md#collection-filter) shows a count beside every
collection: articles under All, or unread or Saved items. While the index is available,
the Tag and History counts are requested under every choice.

The Feed list counts unread and Saved articles in one scan of the index
(`EmbeddingsDb::count_feeds`). It reloads after any
bookmark, annotation, tag, Trash or index drain notification, with a one-second
debounce (`src/providers/FeedsProvider.tsx`). Each reload takes the Feeds' details from
the index and parses only the Atom files that
[changed since they were indexed](../library/library_layout.md#data-ownership-and-derived-indexes).
Topics and Sites reload on the same notifications.
[Feed, Topic and embedding status counts](#feed-topic-and-embedding-status-counts) has
measurements of the Feed and Topic paths. The Site path has not been measured at the
design target.

`count_tags` counts every Tag in one scan of the tagged rows, and
`all_entities_counts` gives the All Items counts. The `annotation_tag_scaling`
fixture has two million rows: 1.8 million Entries, of which 18,000 carry two Tags,
and 200,000 annotations, of which 10,240 carry them. All 220,000 Tagged or
annotation rows are Saved, and 10,000 Entries are unread.

`count_entries` in `crates/xaga-core/src/library/reading_history.rs` counts every
listed or favorite History period from the visits in memory. Under All it reads neither
the index nor the article files. Under Saved it intersects the visits with the Saved
IDs from one query. Under Unread it intersects them with the unread IDs of visited
articles; see [Unread articles in History](#unread-articles-in-history). The
`history_counts_at_design_scale` fixture has two million index
rows, of which 50,000 are Saved, and 100,000 visited articles. Each has three visits,
and each visit has one change of view: 600,000 records in all.

```sh
cargo test --release --locked -p xaga-core --lib annotation_tag_scaling -- --ignored --nocapture
cargo test --release --locked -p xaga-core --lib history_counts_at_design_scale -- --ignored --nocapture
```

One release-build run of the Tag fixture on an Apple M1 Max with macOS 27.2.1 on
2026-12-17 measured:

| Request                     |   Time |
| --------------------------- | -----: |
| All Tags, unread and Saved  | 365 ms |
| All Items, unread and Saved | 259 ms |

One release-build run of the History fixture on the same machine on 2026-12-24
measured three rounds of four periods:

| Request                                  | First round | Later rounds |
| ---------------------------------------- | ----------: | -----------: |
| Read the 19 MB file, 600,000 records     |       48 ms |         0 ms |
| All, four History periods                |       42 ms |     42–43 ms |
| Saved, four History periods              |       93 ms |     90–92 ms |
| Of which, the query for 50,000 Saved IDs |       36 ms |        32 ms |

The load average was above 20 from other work on the host. The file had just been
written, so the figures do not cover a cold file cache. They also do not cover other
hardware. The counts run again, debounced, after every visit, change of reading or
Saved state, and index change. Before 0.32, with one file per visit and a query for
every 1,024 visited articles, the same four periods took 12 to 13 seconds for 300,000
visits.

### Folder counts

`count_folders` counts every [folder in Favorites](../library/favorites.md#folder-collections)
in one scan of the index. It tests each article and annotation against each folder in Rust, so
that an item counts once in a folder. The interface receives three numbers for each folder and
no items. `list_folder_entities` lists one folder with the same test.

The fixture of [`collection_counts_at_design_scale`](#feed-topic-and-embedding-status-counts)
has two million index rows, here without vectors, which these reads do not use. Each folder
holds ten Feeds and a Topic, about 19,000 items. In the cases with a Site, each folder also
holds a Site that no article is from, so every article is compared with it.

```sh
export XAGA_COUNT_DIR="$(mktemp -d)" XAGA_COUNT_VECTORS=0
for step in build folder-counts folder-items; do
  XAGA_COUNT_STEP=$step cargo test --release --locked -p xaga-core --lib collection_counts_at_design_scale -- --ignored --nocapture
done
```

These are medians of five runs of a release build on an Apple M1 Max with macOS 27.2.1 on
2026-12-30. The load average was between 6 and 20 from other work. `XAGA_COUNT_COLLECTIONS` sets
the number of folders, and `XAGA_COUNT_SITES=1` adds the Sites.

| Request                           |  Time | Peak memory |
| --------------------------------- | ----: | ----------: |
| Count 1 folder                    | 0.4 s |      96 MiB |
| Count 20 folders                  | 1.0 s |      98 MiB |
| Count 100 folders                 | 3.4 s |     101 MiB |
| Count 20 folders, with a Site     | 2.0 s |      98 MiB |
| Count 100 folders, with a Site    | 6.2 s |      97 MiB |
| List the 19,000 items of 1 folder | 0.5 s |     255 MiB |

The time grows with the number of folders, because each is tested for each row. The Site of an
article is worked out once for all folders: when each folder did it, 20 folders with a Site took
15.2 s. The counts run again, debounced, after the changes that refresh the Tag counts. The
figures exclude Smart Folders, History Collections, IPC, rendering, and a cold file cache.

## Feed, Topic and embedding status counts

`collection_counts_at_design_scale` measures the counts behind the Feed list, the Topic
list and `xaga embeddings status`, and queries that return the same counts another way.
The fixture has two million index rows with vectors: 1.8 million Entries in 1,000 Feeds
and 200,000 annotations. One million Entries are unread, 240,000 are Saved and 20,000 are
bookmarked. A tenth of the rows match one of 170 Topics. The Feed files take 523 MB
and hold titles, links and one-line summaries, without article text.

These are release builds on an Apple M1 Max with macOS 27.2.1 on 2026-12-25. Each read
ran in its own process, three to seven times. Time is the median, CPU is the process's
CPU time divided by its runs, and memory is its peak physical footprint. The load average
was between 30 and 115 from other work, so elapsed times are high and varied by up to a
factor of seven; CPU time and memory are the better comparison.

| Read                                                               | Results   |   Time |    CPU |  Memory |
| ------------------------------------------------------------------ | --------- | -----: | -----: | ------: |
| **Feed list**, `list_feeds`                                        | 1,000     |  0.4 s |  0.3 s |  23 MiB |
| Of which, one scan of the index, `count_feeds`                     | 1,000     |  0.2 s |  0.3 s |  20 MiB |
| Of which, every Feed's details, `feed_rows`                        | 1,000     |   2 ms |      — |  16 MiB |
| **Feed list** while the index has no Feed details                  | 1,000     |  8.8 s |  8.2 s |  29 MiB |
| Of which, reading and parsing the Feed files                       | 1,000     |  7.8 s |  7.3 s |  21 MiB |
| **Feed list** while an article has no recorded Feeds               | 1,000     | 13.3 s | 12.2 s | 331 MiB |
| Of which, unread and Saved ID sets                                 | 1,240,000 |  1.4 s |  0.6 s | 345 MiB |
| Alternative: the same columns, for rows found by the state indexes | 1,000     |  3.8 s |  3.6 s | 224 MiB |
| Alternative: two count queries for each Feed                       | 1,000     |  6.4 s |  1.5 s |  22 MiB |
| **Topic counts**, `topic_counts`                                   | 170       |  0.2 s |  0.4 s |  21 MiB |
| Alternative: three count queries for each Topic                    | 170       |  0.3 s |  0.2 s |  14 MiB |
| **Embedding status**, `get_embedding_status`                       | 2 kinds   | 11.7 s |  8.8 s | 925 MiB |
| Of which, the totals for each kind                                 | 4 kinds   |   2 ms |      — |  14 MiB |

- **Feed list:** `count_feeds` reads every row and checks the flags in Rust, because a
  filter that uses the state indexes is slower. The list reads each Feed file's size and
  modification time, and parses none of the files while the index is current. The first
  list after Xaga opens costs the same as later ones.
- **Feed list without details:** until recovery has saved every Feed's details, as after
  an upgrade, the list parses the files that lack them. One changed Feed costs one file.
- **Feed list from the files:** until recovery has recorded every article's Feeds, the
  list loads the ID sets instead, and `count_feed_entries_in` normalizes and hashes every
  link in every file, once for the unread count and again for the Saved count.
- **Feed list runs:** the three lists, the scan, the details and the parsing were measured
  again on 2026-12-26, in ten runs each, with a load average between 37 and 76. The ID
  sets and the alternatives are from the earlier runs, so the parts do not add up exactly.
- **ID sets:** cost follows the number of IDs returned. Counting the million unread
  Entries took about 1 ms; reading their IDs took 2.2 s and 285 MiB. The 240,000 Saved IDs
  took 0.3 s, and the 20,000 bookmarked IDs 0.04 s.
- **Topics:** `topic_counts` reads four columns: the kind, the Topics and the two flags.
  Reading each matching row's full summary instead took 1.1 s, 2.0 s of CPU time and 368 MiB.
  The current figures are from a later run on the same day, with a load average of about
  140, so compare CPU time and memory rather than elapsed time.
- **Embedding status:** the filter `vector IS NOT NULL` reads the vector column. Only the
  CLI uses this count.
- **Growth:** in the earlier runs, from 200,000 to two million rows, with ten times as
  many Feeds, the Feed list from the files grew from 2.3 s to 22.3 s.
- **Article text:** in 100 Feed files with 180,000 entries, adding 4 KB of text to each
  entry raised parsing from 0.8 s to 1.6 s of CPU time and peak memory from 21 MiB to
  500 MiB.

The scan counts the Feed IDs saved in each row, and the list from the files counts the
entries in each file. They agree in the fixture. They can differ while a refresh is still
being indexed. The figures exclude IPC,
rendering, a cold file cache, concurrent index writes, and articles in several Feeds or
Topics.

## Index refresh on every read

Every app read first moves its index handle to the latest saved version.
[Index access](index_access.md#freshness)

The `refresh` step of `collection_counts_at_design_scale` times that refresh alone. The
fixture has two million index rows without vectors, because a refresh reads only the
table's metadata. A second connection to the same table changes one row before each
refresh in the second case. These are three runs of 200 refreshes each, with a release
build on an Apple M1 Max with macOS 27.2 on December 25, 2026. The load average was about
8 from other work.

| Since the last refresh           | Median of each run      | Slowest |
| -------------------------------- | ----------------------- | ------: |
| Nothing was saved                | 0.06, 0.12, and 0.11 ms | 0.21 ms |
| Another connection saved one row | 0.22, 0.24, and 0.23 ms | 0.35 ms |

On the same fixture, counting the unread Entries, one of the fastest reads, took 2.0 ms.
The figures exclude a cold file cache, a library on a network drive, and any cached index
data that a read has to load again after the version changes.

## Reads while the index changes

`read_handle_at_design_scale` runs app reads while a writer changes the same table. Each
reader refreshes its handle before each read, as an app command does, and starts the next
read at once. The writer alternates between changing the read status of 64 Entries and
replacing one row, and compacts after every 100 jobs, as the embedding service does. The
readers use clones of the writer's handle, or a connection each.

The fixture has two million index rows with vectors. These are release builds on an Apple
M1 Max on December 25, 2026, with a load average of 19 to 39. Each run took about a minute.
The table gives the medians of two runs with four readers and the writer.

| Read                                   | Shared handle | Own connections |
| -------------------------------------- | ------------: | --------------: |
| Refresh                                |    0.5–0.6 ms |      0.7–0.8 ms |
| All Entities counts                    |      24–32 ms |        20–23 ms |
| 100 Entries by ID                      |     79–102 ms |      127–130 ms |
| All unread IDs                         |   0.80–0.85 s |     0.80–0.86 s |
| All Saved rows                         |     6.1–8.2 s |       6.2–7.1 s |
| Of which, making Entries from the rows |   0.37–0.48 s |     0.38–0.40 s |
| 20 related items                       |   10.3–10.7 s |       9.4–9.8 s |

- **Contention:** connections of their own gave the readers no clear gain. Without the
  writer, a refresh took 0.3 ms and related items took 7.3 s both ways.
- **Freshness:** after its refresh, no read was behind the last finished commit.
- **Compaction:** the first one rewrote the fixture's 20 fragments and took 27 to 34 s with
  four readers. With one reader, the median of six was 0.15 s.

Replacing a row deletes it and then inserts it, in two commits. None of 54 lookups of these
rows found one missing, which is too few to rule it out. The figures exclude IPC, rendering,
a cold file cache, and embedding.

### Reads during compaction

Compaction used to delete every older version at once, including files that a slow read was
still using. It now [keeps them until the next compaction](index_access.md#freshness). Both
rules ran on copies of the same fixture on December 26, 2026, at a load average of 12 to 18.
Each has three runs of about a minute: one reader on the shared handle, four on the shared
handle, and four with their own connections.

|                               | Deleted at once | Kept until the next compaction |
| ----------------------------- | --------------: | -----------------------------: |
| Compactions                   |              21 |                             21 |
| Failed related-items reads    |        29 of 81 |                        0 of 76 |
| Failed reads of all Saved     |         6 of 77 |                        0 of 76 |
| Failed reads of unread IDs    |         1 of 78 |                        0 of 76 |
| Index on disk when opened     |        3.15 GiB |                       3.15 GiB |
| Largest index on disk         |        6.21 GiB |                       6.26 GiB |
| Median refresh, one reader    |         0.24 ms |                        0.32 ms |
| Median compaction, one reader |           61 ms |                          84 ms |

- **Failed reads:** reads and writes never paused, so failures were less frequent in normal
  use. A read that is still running when a second compaction finishes can still fail.
- **Disk:** both rules peak while the first compaction rewrites the whole fixture. The
  replaced files then stay until the next compaction, instead of being deleted at once.
- **Read times** do not compare between the rules with four readers, because a failed read
  leaves more of the machine to the others. With one reader, the median times of related
  items and of all Saved rows differed by less than 5%.

## Library filter

The [library filter](../library/favorites.md#library-filter) sets a context query
that finds the matching items and that each Smart Folder query extends
([`match_library`](../../../crates/xaga-core/src/query/library_filter.rs)).
The measurements are release builds on an Apple M1 Max with 32 GiB, on a
machine that was also doing other work.

`library_filter_scaling` measures a library without Topics, so mostly the
cost of finding the matching items. Of the items, 10% were annotations, 1%
carried the tag, and 0.1% contained the word. Medians of three runs:

| Items   | Tag (ms) | Words (ms) |
| ------- | -------: | ---------: |
| 20,000  |        8 |          9 |
| 40,000  |       13 |         14 |
| 80,000  |       15 |         16 |
| 160,000 |       23 |         26 |

Scaling the largest point in proportion gives about 0.3 s for either at the
declared target, assuming the same shares of matching items and a warm file
cache.

`library_filter_topic_scaling` adds 171 Topics, with 510 matching items, and
writes the rows before the Topics load, as in a library from before Topic
matches were saved. One release run each, in milliseconds:

| Items   | First fill | Recovery, nothing to correct | Topic edit moving about half the rows | All Topic counts | Filter, tag | Filter, words |
| ------- | ---------: | ---------------------------: | ------------------------------------: | ---------------: | ----------: | ------------: |
| 20,000  |      1,019 |                           11 |                                   114 |                7 |           8 |            11 |
| 40,000  |      1,997 |                           18 |                                   198 |               14 |           9 |            13 |
| 80,000  |      4,112 |                           35 |                                   456 |               25 |          12 |            22 |
| 160,000 |      8,982 |                           68 |                                 1,299 |               51 |          18 |            37 |

Before Topic matches were saved, the same filters took 1,010 to 2,507 ms at
10,000 and 40,000 items, because each Topic ran its own query. Counting now grows
with the matching items. Recovery scores rows only against the Topics whose
[record](../library/library_layout.md) is missing. With every record present it reads
only the rows that list a Topic, to remove deleted ones, which suggests about
1 s at the declared target. The first recovery without records scores every row
against every Topic. Before the records, every start did: 6,883 ms at 160,000 rows with
nothing to correct. The first fill also rewrites every row; it grows in proportion to the
library, which suggests about 110 s at the declared target. A Topic edit reads every vector, about 0.2 s at 160,000 rows, and then
rewrites the rows that started or stopped matching. Rewrites go 8,192 rows per commit; at
1,024 the edit above took 4.4 s at 160,000 rows, growing faster than the rows.
The edit that moves half the library grows slightly faster than in proportion,
so its time at the declared target is not established. Neither test has Feeds
or Reading History, and end-to-end latency in the app is unmeasured.

Feeds are counted from the `feeds` list of the matching rows, so their cost
grows with the matching items, not with the number of Feeds or their files. A
log from a library with 104 Feeds and about 500 matching items showed 1.5 to
2.2 s per match for reading the Feed files, before the index recorded Feed
membership.

## Reading History queries

Reading History keeps every visit in [one append-only
file](../library/library_layout.md#reading-history). The first request reads all of it
into memory, and later requests read only what was added. A list keeps the latest
qualifying visit of each article in the period, newest first, and then reads each of
those articles' metadata one file at a time. A list filter also reads each of them, but
a library filter first drops the articles that it does not match. See
`crates/xaga-core/src/library/reading_history.rs`.

The memory held grows with the number of records, and nothing shortens the file. The
time to list a period grows with the articles visited in it. The peak memory of a list
has not been measured at the design target.

### Unread articles in History

`crates/xaga-core/src/query/history.rs` finds the visited articles that are unread. It
streams the unread IDs from the index and keeps only the visited ones, for the sidebar
counts and for a list opened under **Unread**. The `history_unread_at_design_scale`
fixture measures this and compares other ways to find them. It has two million
index rows without vectors, and 20,000 or 100,000 visited articles with three visits
each over 300 days. Only 50 visited articles are unread, because opening an article
marks it read. Unread articles that were never visited make up the rest of the backlog.

Release-build runs on an Apple M1 Max with macOS 27.2.1 on 2026-12-26 measured whole
requests, in two passes of seven rounds. Each figure covers finding the articles, and
then counting four periods or reading the listed files. A range gives the medians of the
passes and, for the lists, of Last 30 days and Year to date:

| Request            | Visited | 100,000 unread | 1 million unread | 1.9 million unread | Peak memory |
| ------------------ | ------: | -------------: | ---------------: | -----------------: | ----------: |
| Count four periods |  20,000 |       23–24 ms |         84–85 ms |             102 ms |           – |
| Count four periods | 100,000 |       45–46 ms |       114–115 ms |         141–142 ms |   65–69 MiB |
| List under Unread  |  20,000 |       23–34 ms |            95 ms |         113–127 ms |           – |
| List under Unread  | 100,000 |       27–80 ms |        87–148 ms |         104–175 ms |   80–88 MiB |

The load average was between 7 and 9 from other work, without compilers running. The
first round took up to three times as long as the median. Peak memory is for the whole
test process, from one run of one round for each backlog.

The rest of this section compares the ways that were considered. Those runs, on the same
day, measured each step in its own process, in two passes of seven rounds. The load average was between 1.8 and
4.4. A range gives the medians of the two passes. The first pass was often slower, so
small differences mean little. With 100,000 visited articles:

| Way to find them                         | 100,000 unread | 1 million unread | 1.9 million unread |      Peak memory |
| ---------------------------------------- | -------------: | ---------------: | -----------------: | ---------------: |
| Load every unread ID, then compare       |       38–67 ms |       206–262 ms |         432–445 ms | 50, 183, 323 MiB |
| Stream the unread IDs, keep visited ones |       31–53 ms |         68–93 ms |         128–130 ms |        42–44 MiB |
| Look up visited articles, 1,024 a query  |      2.3–4.4 s |        2.3–2.9 s |          2.3–2.5 s |      100–103 MiB |
| Look up visited articles, 10,000 a query |     528–731 ms |       558–566 ms |         530–585 ms |     not measured |
| Query a visited column                   |         3–6 ms |           3–4 ms |               3 ms |        21–22 MiB |

Peak memory is for the whole test process, from one run of one round for each backlog.
With 20,000 visited articles, streaming took 29–104 ms and lookups of 10,000 took
107–199 ms. Eight lookups at once were not consistently faster than one.

Counting four periods from the IDs found adds 26–28 ms, or 5–6 ms with 20,000 visited
articles. That is also what each request would cost if the unread state of visited
articles were kept in memory. The time to fill such a copy was not measured.

The index has no visited column, so the fixture used `is_favorite` in its place. With
one million unread articles, recording a visit took 22 ms at the median. Clearing
100,000 visits took 15 s, and setting them again in updates of 1,024 took 425 s, each
in one run.

Without the index, opening a period under **Unread** reads the file of every article
visited in it. Given the unread visited IDs, `list_entries` reads only those files. The
second column leaves out the time to find the IDs:

| Visited | Period       | Every file read | Unread IDs given |
| ------: | ------------ | --------------: | ---------------: |
|  20,000 | Last 30 days |      540–630 ms |           4–5 ms |
|  20,000 | Year to date |       3.3–3.5 s |         17–18 ms |
| 100,000 | Last 30 days |       2.9–3.0 s |         10–18 ms |
| 100,000 | Year to date |         18–26 s |        56–104 ms |

With every file read, the first round took up to about twice as long as the median. The
files had been written a few hours earlier, so the figures do not cover a cold file
cache.

## Mark All Read

The `mark_all_read_at_design_scale` fixture marks 2,000 of 2,000,000 index rows
read, and makes single status changes on other Entries while that runs. It
compares one `UpdateState` job per Entry, which the UI's earlier per-Entry commands
produced, with the save and index steps of `mark_entries_read` at three batch
sizes.

One release build run on an Apple M1 Max with macOS 27.2 measured:

| Path              | All indexed | First UI update | Single change, median | Single change, longest |
| ----------------- | ----------: | --------------: | --------------------: | ---------------------: |
| Idle              |           — |               — |                 18 ms |                  31 ms |
| One job per Entry |      33.8 s |          0.24 s |                     — |                 33.7 s |
| Batches of 64     |      16.2 s |           0.8 s |                420 ms |                 859 ms |
| Batches of 256    |      17.4 s |           2.4 s |                289 ms |               1,578 ms |
| Batches of 1,024  |      17.1 s |           9.0 s |                294 ms |                 442 ms |

A single change's time runs from the request until its UI event. With one job per
Entry it waited out the operation: its file write alone took 16.6 s behind the
other writes, and only two changes could be sampled. With batching its file write
took about 70 ms at the median.

The first UI update waits for a full batch of files to be saved, so an operation
on fewer Entries than the batch size updates the list only after all are saved.
`mark_entries_read` uses `INDEX_BATCH_SIZE` (64): the smallest batch updated the
list soonest, at the cost of the longest typical wait for a single change made
during the operation.

The rows have short synthetic content and no vectors. The fixture calls the writer
and embedding service directly, leaving out IPC, webview event handling, and
concurrent feed or embedding work. `UpsertBatch` has not been measured.

## Entry embedding writes

The Entry row is normally present when vector computation starts. A build of the whole
index writes pending rows in batches and then finds them in the index. An incremental
upsert reconciles the row and clears an obsolete vector before it queues
embedding. The embedding job reads the row to decide whether to reuse the
vector. It writes the vector only to a pending row whose checksum matches the
input, then saves that row by deleting and inserting it in two commits.
[Recovery dispatch](../../../crates/xaga-core/src/recovery/dispatch.rs) ·
[Embedding pipeline](../../../crates/xaga-core/src/embeddings/pipeline.rs) ·
[Index mutations](../../../crates/xaga-core/src/embeddings/db/mutations.rs)

Incremental recovery queues the ID of each Entry or Topic to correct and reads its
file again when the message runs. Each corrected Entry therefore adds a read of its
file, the tag registry, and the favorites store. Each corrected Topic adds a read of its
file and the favorites store. This cost has not been measured. It grows with the number
of corrected records, not with the size of the library.

A targeted update can match the Entry by ID and by the checksum of the
computed input. The checksum on the matching row already describes that input.
Keeping the checksum predicate on the write prevents stale queued content from
replacing a newer projection. Updating the vector through LanceDB preserves
the other column values and commits once. Lance 9.0.0 internally scans and
rewrites the matching full rows into new fragments, so it still creates
compaction work.

A matching-row update cannot repair row identity. Zero updated rows can mean
that the row is missing or that the queued input is stale. A missing row needs
reconciliation from the authoritative file if the Entry still exists. A
checksum mismatch should leave the current projection and its vector alone.
An update can also match multiple identical IDs. Its returned count is known
after the write, so it cannot enforce uniqueness beforehand. The current
delete-and-insert write removes all duplicates with that ID. A candidate
implementation could check for up to two matches by ID during its existing
read and route duplicate IDs through reconciliation. The current read uses
`limit(1)`. Recovery can reconstruct a missing or pending projection from the
library files. A committed targeted update preserves the row and its
checksum together.

Run the isolated measurement with:

```sh
cargo test --release --locked -p xaga-core --lib entry_vector_write_at_design_scale -- --ignored --nocapture
```

The fixture bulk-loads two million synthetic Entry rows with null vectors,
then times equal numbers of interleaved delete-and-insert and targeted writes.
It first fills pending rows before scalar index creation, as in a fresh
recovery. It then builds production scalar indexes and writes new vectors to
the same sample of rows. The second pass exercises writes on an established
table. Routine incremental jobs usually fill pending rows because row
reconciliation already clears stale vectors. The run
also measures model compute separately when the verified default model is
installed.

The embedding service checks for higher-priority work between jobs. A queued
foreground job can wait for the active embedding job and any synchronous
compaction it triggers. The fixture times individual index writes and does not
measure foreground queue latency or a long run across successive compactions.
[Embedding service](../../../crates/xaga-core/src/embeddings/service.rs)

Two release-mode runs on an Apple M1 Max running macOS 27.2.1 with
LanceDB 0.33.0 produced the measurements below. There were 24 samples per
write path and 48 row reads per phase in each run. Model compute used a
synthetic 270-word body after model load and warmup. The ranges span the
two runs.

| Operation                  | Median (ms) | Sample max (ms) |
| -------------------------- | ----------: | --------------: |
| Model compute              | 65.11–89.19 |    77.30–237.44 |
| Fresh, row lookup          | 54.95–56.99 |    64.23–100.08 |
| Fresh, delete and insert   | 37.36–38.03 |     48.74–65.24 |
| Fresh, targeted write      | 80.36–82.98 |    90.20–150.71 |
| Indexed, row lookup        |   1.47–1.63 |      2.14–10.59 |
| Indexed, delete and insert |   5.86–5.98 |      7.29–20.86 |
| Indexed, targeted write    |   5.96–6.13 |      7.44–29.15 |

The probe verified that the targeted write changes the vector and preserves
the checksum, state, tags, and memberships. It matched zero rows for a stale
checksum or missing ID and two rows for a duplicate ID. The vector and
checksum survived closing and reopening the table.

Keep the current Entry vector write path on this evidence. The targeted
write took about twice as long before scalar index creation and showed no
material median benefit on the indexed table. The measured targeted write
also excludes any added uniqueness check. These samples cover per-write
costs at the design-scale row count. Full-rebuild completion time,
compaction over a prolonged run, and end-to-end foreground latency remain
unmeasured.

## Fresh recovery memory

A build of the whole index has two stages. A scan sends rows to the embedding service
through a channel that holds one batch, and the service writes each batch and drops it.
Then the service finds rows without a vector, 256 at a time, and reads their files again.
[Stages of a build](crash_consistency.md#stages-of-a-build) ·
[Scan](../../../crates/xaga-core/src/recovery/staged.rs) ·
[Service side](../../../crates/xaga-core/src/embeddings/service/staged_build.rs)

`fresh_recovery_memory_at_design_scale` measures both stages without a model. Each step ran
once in its own process, as a release build on an Apple M1 Max with 32 GB of memory and
macOS 27.2, on December 26, 2026. Memory is the peak physical footprint. Other work kept
the load average between 8 and 39, so the times are rough.

### Rows

- **Before** kept every parsed record until the scan ended, inserted the rows, and queued
  each record until its vector was computed.
- **Scan alone** drops each record as it is read. It shows what the scan itself keeps.
- **Staged** is the current design.

|  Articles |   Text |    Before | Scan alone |  Staged | Before, time | Staged, time |
| --------: | -----: | --------: | ---------: | ------: | -----------: | -----------: |
| 1,000,000 | 1.7 KB | 2,963 MiB |    424 MiB | 387 MiB |        322 s |        253 s |
| 2,000,000 | 1.7 KB | 6,212 MiB |    838 MiB | 760 MiB |        467 s |        288 s |
|   500,000 |  10 KB | 5,942 MiB |    218 MiB | 214 MiB |        264 s |        146 s |

- **The limit.** The staged design may use at most 256 MiB more than the scan alone. It
  used 4 to 78 MiB less at every size.
- **What the scan keeps.** The scan grows by about 0.4 KiB for each article even when
  records are dropped. It keeps the ID of every record and the Feeds of every article. The
  share of each was not measured.
- **Batch size.** An earlier test with batches of 1,024 rows used 714 MiB more than the
  scan alone at two million articles, and batches of 8,192 used 24 MiB more. The number of
  commits is the likely cause, but it was not isolated.

Every article was in one Feed. There were 1,000 Feeds and 170 Topics, and no annotations,
tags, or Trash.

### Vectors

Each run wrote 1,000 vectors to the index that the first stage left. The vectors took no
time to compute, so these times leave the model out.

|  Articles |   Text | Peak memory | Find 256 rows, longest | Read a file | Read again and write | Compaction, per vector |
| --------: | -----: | ----------: | ---------------------: | ----------: | -------------------: | ---------------------: |
|   500,000 | 1.7 KB |     738 MiB |                  11 ms |      5.9 ms |                69 ms |                  11 ms |
|   500,000 |  10 KB |     802 MiB |                  44 ms |      7.6 ms |                96 ms |                  14 ms |
| 1,000,000 | 1.7 KB |   1,132 MiB |                  10 ms |      9.6 ms |                94 ms |                  16 ms |
| 2,000,000 | 1.7 KB |     950 MiB |                   9 ms |     12.6 ms |                97 ms |                  12 ms |

- **Memory does not grow with the text that waits.** With 500,000 articles, about six times
  the text added 64 MiB. It did not follow the number of rows either: two million articles
  used less than one million. Each size ran once, so the cause of that difference is not
  known. Compaction takes most of the memory. With one million articles, 50 vectors, which
  are too few to start one, peaked at 61 MiB. Compaction already ran this often before.
- **Reading a file again** takes much less time than the 62 ms for its vector. It includes
  the favorites store and, in this fixture, files that the cache may no longer hold.
- **Writing** a vector looks its row up and then deletes and inserts it, without an index on
  the ID. See [Entry embedding writes](#entry-embedding-writes). The stages did not change
  this cost.
- **Finding rows** stops at the last row it needs. Rows that wait stay at the front of the
  table while written ones move to its end. The last search of a pass reads the whole table
  instead. Neither that search nor a table with most of its vectors was measured.

See [Design-scale benchmarks](../../development/verification.md#design-scale-benchmarks)
for the command.

## Index rebuild

A rebuild has two stages. The first reads every file and writes the rows in batches. The
second computes one vector at a time and writes it to its row.
[Rebuild order](crash_consistency.md#index-rebuild) ·
[Estimate](../../../crates/xaga-core/src/embeddings/rebuild.rs)

`index_rebuild_at_design_scale` rebuilds a temporary library of synthetic 270-word
articles through the embedding service. These are release builds on an Apple M1 Max with
32 GB of memory and macOS 27.2. Row times are from December 26, 2026: the median of three
runs, or of four for 100,000 articles. Vector times are from one run on December 25. Other
work was running on the machine. All of these are from before the two stages overlapped the
scan with the inserts and read the files again.

| Articles |   Rows | Per article | Vectors | Per article |
| -------: | -----: | ----------: | ------: | ----------: |
|      250 | 0.02 s |     0.07 ms |  14.8 s |       59 ms |
|    1,000 | 0.05 s |     0.05 ms |  59.8 s |       60 ms |
|    4,000 | 0.13 s |     0.03 ms | 248.1 s |       62 ms |
|   10,000 | 0.34 s |     0.03 ms |       — |           — |
|   50,000 | 1.73 s |     0.03 ms |       — |           — |
|  100,000 | 3.95 s |     0.04 ms |       — |           — |

Both stages grew linearly from 4,000 articles up. Reading the files took more than three
quarters of the first stage at those sizes, so its progress counts files. The app
multiplies the number of Entries, Topics, and Feeds by 0.04 ms and 62 ms to say how long each stage takes. At
those rates, vectors would take about 10 minutes for 10,000 articles and 1.7 hours for
100,000. Vectors were not measured above 4,000 articles.

The app presents the times as approximate because these can make a rebuild slower:

- a slower Mac, or other work on it. An earlier run of 250 articles, with more builds
  running, took 101 ms for each vector. On an overloaded Mac, the row stage for 100,000
  articles took up to 126 s, before recovery read and parsed each file in one task.
- annotations, which the count leaves out and which each need a vector;
- longer articles;
- files that are not in the file cache. The fixture had just written its files;
- Entries without a saved `id`. Recovery writes one to each file first, which took
  about 15 ms per article.

See [Design-scale benchmarks](../../development/verification.md#design-scale-benchmarks)
for the command.

## Fresh recovery reads and batches

Recovery reads four Entry files at once and handles them in the order they were listed. It
reads, checks, and parses each file in one task on the blocking pool. A build of the whole
index inserts the rows in batches of 4,096 while it reads. The values are `ENTRY_READS` and
`ROW_BATCH`. Before December 26, 2026, recovery
read one file at a time, parsed it twice on the service's thread, and inserted 1,024 rows
at a time.
[Source walk](../../../crates/xaga-core/src/recovery/embeddings.rs) ·
[Batches](../../../crates/xaga-core/src/recovery/staged.rs)

`bulk_insert_at_design_scale` measures the reads and the inserts apart from each other,
on one thread, as in the embedding service. These are release builds on an Apple M1 Max
with 32 GB of memory and macOS 27.2, on December 25, 2026. Other work kept the load
average between 6 and 31, so small differences mean little.

### Reads

The table gives the time per file for 20,000 files with 1.7 KB of text. "Separate
steps" reads with Tokio's file API and parses twice on the service's thread, as recovery
then did. "One task" reads and parses each file in one task on the blocking pool. Both
return the files in the order they were listed.

| Files at once | Warm, separate steps | Warm, one task | Cold, separate steps | Cold, one task |
| ------------: | -------------------: | -------------: | -------------------: | -------------: |
|             1 |               172 µs |          58 µs |       323 and 340 µs | 208 and 242 µs |
|             4 |                78 µs |          21 µs |       109 and 111 µs | 115 and 117 µs |
|             8 |                63 µs |          14 µs |                    — |              — |
|            16 |                59 µs |          12 µs |       136 and 230 µs | 157 and 173 µs |
|            32 |                60 µs |          12 µs |       139 and 161 µs | 144 and 153 µs |

The warm times are from the last of three rounds. The first two ran under a heavier load
and were slower. For the cold times, the files were on a disk image that was detached
and attached again before each run. The image may limit more than four reads at once, and
other builds were running during most cold runs.

### Batches

The table gives the times for two million rows without vectors, from articles with 200
bytes of text. Peak memory includes the compaction at the end. App reads are the 95th
percentile of the All Items counts, repeated during a separate run.

| Rows in a batch | Commits | Insert | Peak memory | App read, p95 | Compaction |
| --------------: | ------: | -----: | ----------: | ------------: | ---------: |
|           1,024 |   1,954 | 15.0 s |   1,354 MiB |        225 ms |      5.1 s |
|           4,096 |     489 |  5.7 s |     787 MiB |         61 ms |      1.6 s |
|          16,384 |     123 |  3.5 s |     756 MiB |         39 ms |      1.3 s |

With 100,000 rows and 1.7 KB of text, batches of 256 took 18 to 22 µs for each row,
1,024 took 12 to 15 µs, 4,096 took 7 µs, and 16,384 and 65,536 took 6 to 7 µs. Peak
memory was 113 to 120 MiB for 1,024 and 4,096, 174 to 177 MiB for 16,384, and 331 to
332 MiB for 65,536.

### The row stage

`index_rebuild_at_design_scale` compared recovery with 100,000 articles after each change,
on December 26, 2026. In each comparison the two versions ran in alternating order, and
the table gives the median and the range.

Four files at once and 4,096 rows at a time, six runs each, at load averages between 13
and 25:

|                  |                Before |              After |
| ---------------- | --------------------: | -----------------: |
| Reading files    | 12.8 s (10.7 to 27.0) | 8.1 s (7.7 to 8.9) |
| Inserting rows   |    1.2 s (1.1 to 2.6) | 0.8 s (0.7 to 0.8) |
| Row stage        | 13.9 s (11.8 to 29.6) | 8.8 s (8.5 to 9.7) |
| Interactive wait | 13.9 s (11.9 to 29.8) | 8.8 s (8.5 to 9.7) |
| Peak memory      |               664 MiB |            666 MiB |

Sixteen earlier runs, at load averages between 27 and 81, are left out. Bursts of other
work slowed both versions, and the row stage took between 10 and 126 s. Neither version was
faster in all of those pairs.

Then one task for each file, four runs each, at load averages between 15 and 40:

|                  |               Before |               After |
| ---------------- | -------------------: | ------------------: |
| Reading files    | 10.2 s (9.1 to 10.7) | 3.1 s (2.7 to 12.4) |
| Inserting rows   |   0.8 s (0.8 to 0.8) |  0.8 s (0.8 to 2.7) |
| Row stage        | 11.0 s (9.9 to 11.5) | 3.9 s (3.6 to 15.0) |
| Interactive wait | 11.1 s (9.9 to 11.6) | 4.0 s (3.6 to 15.1) |
| Peak memory      |              667 MiB |             665 MiB |

One run after the change took 15.0 s, as the load rose to 38. The other three took 3.6 to
4.0 s. The files were in the file cache. The benchmark of the reads alone found no gain for
files that were not, and rebuilds were not measured that way.

### A recovery that changes nothing

The app also reads every Entry file when it starts, to find what to correct. The
`unchanged` step of `fresh_recovery_memory_at_design_scale` times that with 100,000 current
articles and no Feeds, on one thread. In six runs each, one task for each file took a median
of 3.9 s (2.6 to 9.1), and separate steps took 9.1 s (7.1 to 21.3). Peak memory was 341 and
356 MiB, and 344 and 359 MiB. It includes filling the index.

### Interactive work

The embedding service handles Interactive messages between two batches of rows and between
two vectors. `index_rebuild_at_design_scale` sends one Interactive message after another, 50
ms after each reply, and reports the longest wait. Before the stages were split, it sent one
message as the rebuild started. The runs with 100,000 articles alternated between the two
versions on December 26, 2026, at load averages between 15 and 20.

|                  |         Before |         Staged |
| ---------------- | -------------: | -------------: |
| Row stage        | 11.0 to 15.2 s |  8.0 to 20.2 s |
| Interactive wait | 11.1 to 15.4 s | 0.17 to 0.48 s |

Each range covers three runs. The staged runs also answered 99 to 205 messages, so the row
times are not a like-for-like comparison.

While the vectors of 1,000 articles were computed, the longest of 1,001 waits was 1.4 s. A
message can wait for a vector and for the compaction that follows Interactive work. Messages
sent this often made each vector take 195 ms instead of about 60 ms, because that compaction
then ran before almost every vector.

Row stages have not been measured for files that need an ID or a new Tag, which the library
writer saves one at a time.
