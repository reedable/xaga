# Formatting

Formatting is a completion requirement for repository changes, including
documentation and formatting-only work.

Run `npm run format` after editing files supported by the repository formatter.
Review the resulting diff to confirm formatting changes are mechanical and
preserve behavior and document meaning.

After the final edits, run `npm run format:check` across the repository.
Resolve failures anywhere in the checked files before reporting completion.
Rerun the check if subsequent edits change checked files.

For Rust changes, also follow [Rust formatting](rust_formatting.md), including
`cargo fmt --all` and `cargo fmt --all --check`. The npm formatter does not
replace these Cargo workspace checks.

Perform required formatting and checks without reporting routine successful
results in progress updates or completion messages. Report formatting only when
there is a failure, a blocker, or a consequence requiring the user's attention,
or when the user explicitly asks for the results.
