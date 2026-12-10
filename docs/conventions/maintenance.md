# Maintenance

## Review trigger

When entering a new minor development cycle at `x.y.0-dev`, remind the user to
choose whether to run
[`$sweep-dead-code`](https://github.com/reedable/reedable/blob/main/skills/maintenance/sweep-dead-code/SKILL.md)
or [`$sweep-hotspot`](https://github.com/reedable/reedable/blob/main/skills/maintenance/sweep-hotspot/SKILL.md)
during development, before release candidate stabilization.

## Xaga dead-code sweep

For Xaga's dead-code sweep, use `knip` for TypeScript exports and files and audit
the public `xaga-core` API against its consumers, including `xaga-cli` and
`src-tauri`. Follow the [code visibility convention](code/visibility.md) and the
applicable [completion gate](../development/verification.md#completion-gate).
