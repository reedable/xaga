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
- **External changes use recovery.** Migrations and external editors such as
  Obsidian have no command handler reporting their changes. Recovery reconciles
  the saved files on its next run; these changes are not synchronized live.
