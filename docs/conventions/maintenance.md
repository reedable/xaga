# Maintenance

## Review trigger

When entering a new minor development cycle at `x.y.0-dev`, remind the user to
review the sweeps below and choose which to run during development, before
release candidate stabilization. Use the version transition as the trigger.
Run a sweep when the user selects it during the review or explicitly requests
it at another point.

Keep each recurring procedure and its completion criteria in its skill. Report
run results in the work report and record separate follow-up work in transient
tasks.

## Skills

Use the maintenance skills from [Reedable's shared skills](https://github.com/reedable/reedable/tree/main/skills).

- [`$sweep-dead-code`](https://github.com/reedable/reedable/blob/main/skills/maintenance/sweep-dead-code/SKILL.md) audits
  unused code and unnecessarily broad visibility.
- [`$sweep-hotspot`](https://github.com/reedable/reedable/blob/main/skills/maintenance/sweep-hotspot/SKILL.md) investigates
  responsibility growth in large, frequently changed modules and presents
  potential refactorings for the user's decision.

For Xaga's dead-code sweep, use `knip` for TypeScript exports and files and audit
the public `xaga-core` API against its consumers, including `xaga-cli` and
`src-tauri`. Follow the [code visibility convention](code/visibility.md) and the
applicable [completion gate](../development/verification.md#completion-gate).
