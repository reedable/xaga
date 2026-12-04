# Verification workflow

Before editing, follow the [repository instructions](../../AGENTS.md) to find
the engineering principles and Xaga documentation applicable to the work.

Choose checks using `package.json`, the relevant development documentation, and
the shared release pipeline in `.github/workflows/release-pipeline.yml`. A generic Git whitespace
check does not establish compliance with the repository formatter. Follow the
shared [formatting requirements](../conventions/code/formatting.md) for every edit,
and run behavior checks appropriate to the change.

## Completion gate

Before the final formatting check, review affected documentation
against the implementation. Search the relevant architecture and development
docs, User Guide, and training for names, controls, or behavior that changed.
Check each match in context and update descriptions that no longer
match the implementation.

For prose-only documentation changes, including ideas, task documents, and
repository instructions, review the content against the request and applicable
requirements and follow the shared [formatting requirements](../conventions/code/formatting.md).
That is the completion gate for these changes; do not run compilation,
behavioral tests, or `npm run verify:completion`. Determine scope from the work
being completed, not unrelated changes already present in the working tree.
Changes to executable examples, doctests, generated inputs, or configuration
that affects builds or runtime behavior are not prose-only changes.

For changes that affect behavior, choose verification proportionate to what the
change can affect. Identify the affected behavior and dependencies, then run the
checks that establish those requirements. Include relevant checks for each part
of a mixed change; accompanying documentation does not expand the behavioral
testing scope. Determine scope from the work being completed, not unrelated
changes already present in the working tree.

Broaden verification when affected dependencies, failures, or unresolved
uncertainty provide a concrete reason. Do not run unrelated suites merely because
a change includes executable code or configuration. Use `npm run verify:completion`
when the affected scope warrants the full repository suite or another applicable
requirement explicitly calls for it.

The full command runs lint with warnings rejected, repository formatting,
TypeScript, reader CSP verification, Rust formatting, browser tests, all-target
workspace compilation, headless tests, and native tests. Rust compiler and
documentation warnings are errors throughout the command. It stops at the first
failure and requires the documented macOS desktop test environment.

Apply the applicable native smoke procedures and the
[least-visibility checklist](../conventions/code/visibility.md#operating-checklist).
Compiler success alone cannot establish that a public symbol needs its visibility.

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

# Annotation tag scaling
cargo test -p xaga-core annotation_tag_scaling -- --ignored --nocapture
```

For the tag upgrade curve, run the scaling point with `XAGA_TAG_SCALE_ROWS`
set to 2048, 4096, 8192, 16384, 32768, 65536, and 131072. To measure peak memory
separately from compilation, run the emitted `xaga_cli` test executable under
`/usr/bin/time -l` with `tag_upgrade_scaling_point --ignored --nocapture` and the
same environment variable.

## Native shutdown verification

`cargo test -p xaga --test window_shutdown --locked` runs the production
main-window close and Quit handlers in isolated native child processes. It holds
startup open while a write is pending, repeats close and Quit, verifies the saved
article, and checks that a restarted successor acquires the library lock.
The fixture keeps a command's writer handle alive through close, Quit, and
restart.
Read-only close must leave the fixture directory untouched. The test uses blank
webviews and temporary libraries, without opening account settings or user data.
It is included in `npm run test:gui` and requires a macOS desktop session.

`app_menus_theme` exercises the production menu builder and theme event routing,
checks native theme checkmarks, and applies shared theme helpers to existing and
new fixture windows without reading or writing account settings. It is included
in the native suite. It verifies native coordination; frontend theme rendering
is covered separately by UI and browser checks.
