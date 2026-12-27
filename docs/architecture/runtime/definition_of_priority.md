# Definition of Priority

## Xaga scheduling tiers

- **`Tier` specifies priority; `Message` specifies the action.** The same job can use
  different tiers depending on its producer. A live save queues `UpdateVector` as
  Regular; recovery queues it as Maintenance. The action is the same, but its
  urgency differs. Keep the enums separate rather than defining actions by tier
  (`crates/xaga-core/src/embeddings/service.rs`).
- **Adding a feed.** A user who called `add_feed` is waiting
  for article rows to appear, so the database upsert uses Interactive. The
  following embedding work does not block that view and uses Regular
  (`src-tauri/src/commands/feed_ingest.rs`).
- Feed row upserts and embeds use the same tier for each operation.

  | Feed operation                  | Upsert      | Embed       |
  | ------------------------------- | ----------- | ----------- |
  | Add, including re-add and retry | Interactive | Interactive |
  | Edit                            | Interactive | Interactive |
  | Import                          | Maintenance | Maintenance |
  | Refresh                         | Maintenance | Maintenance |
  | Recovery                        | Maintenance | Maintenance |

- The service processes tiers strictly highest-first: Control > Interactive >
  Regular > Maintenance, using biased `select!` in `run_loop`
  (`crates/xaga-core/src/embeddings/service.rs`).
- Shutdown uses the highest tier, Control (T0).
