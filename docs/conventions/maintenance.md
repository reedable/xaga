# Maintenance

## Review trigger

When entering a new minor development cycle at `x.y.0-dev`, remind the user to
choose whether to run `$sweep-dead-code` or `$sweep-hotspot` during development,
before release candidate stabilization.

## Xaga dead-code sweep

For Xaga's dead-code sweep, use `knip` for TypeScript exports and files and audit
the public `xaga-core` API against its consumers, including `xaga-cli` and
`src-tauri`. Follow the [code visibility convention](code/visibility.md) and the
applicable [completion gate](../development/verification.md#completion-gate).
