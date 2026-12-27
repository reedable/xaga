# Frontend tooling

Use `npm ci` to install the locked toolchain. TypeScript 7 supplies `tsc`;
Oxlint runs lint checks, and Oxfmt handles formatting.

- `npm run lint` checks the existing TypeScript/TSX lint scope.
- `npm run lint:fix` applies available safe lint fixes.
- `npm run format` formats supported files, respecting `.gitignore`.
- `npm run format:check` checks formatting without writing files.
- `npm run typecheck` checks both TypeScript projects.
- `npm run types:generate` rewrites the files generated from Rust.
- `npm run types:check` checks that the generated schemas match the generated types.
- `npm run ui:build` checks CSP hashes, checks types, and builds the frontend.
- `npm run test:scripts` includes regression tests for the lint configuration.

## Lint compatibility

`.oxlintrc.json` explicitly carries forward the previous ESLint rule severities
and options rather than relying on Oxlint's different defaults. TypeScript's
compiler handles checks that the previous TypeScript ESLint configuration had
disabled, such as undefined names. Legacy octal literals are rejected by the
parser in modules, so the former `no-octal` rule needs no replacement.

The local JavaScript plugin in `lint-rules/` requires every `IconButton` to
carry a native `title`, which macOS draws as its own tooltip. A disabled button
swallows the pointer events the tooltip needs, so its `title` goes on a `span`
directly around it. A MUI `Tooltip` is rejected: it would stack a second,
differently styled tooltip over the native one.

Basic Hooks checks and React Refresh use Oxlint's native rules. React Compiler
checks use `eslint-plugin-react-hooks` through Oxlint's JavaScript plugin API:
several have no native equivalent, and the native implementations of `refs`
and `set-state-in-effect` reported additional errors on code accepted by the
previous plugin. Keeping the original Compiler rules preserves that behavior.
ESLint remains a transitive peer dependency of this plugin; the lint command
does not run ESLint. Lint checks do not depend on `typescript-eslint` or the
TypeScript 5/6 compiler API.

When updating Oxlint, run the lint regression tests and the full lint command.
Reassess native React Compiler rule parity before removing the JavaScript plugin.

## Generated types

Rust defines the event names, the error codes, and the type of every structured
payload that a command or event sends to the UI. `src-tauri/src/typescript.rs`
lists them. After changing one, run `npm run types:generate` and commit the result. A Rust test and `npm run test:scripts` fail when the
generated files are stale.

- `src/platform/generated/names.ts` holds the event names and error codes.
- `src/platform/generated/capabilities.ts` holds the entity capabilities, such as
  `Commentable` and `Document`. Each is declared once, in
  `crates/xaga-core/src/domain/capabilities.rs`, which also defines its Rust trait.
  `src/domain.ts` builds the UI types from them.
- `src/platform/native/generated/` holds the payload types, their Zod schemas, and
  sample payloads serialized by Rust. The UI tests parse the samples with the
  schemas.

To add a payload type, derive `ts_rs::TS` behind `xaga-core`'s `typescript` feature,
send its fields in `camelCase`, and add its declaration and a sample to
`typescript.rs`. Parse the payload with its schema where the UI receives it.
`src/platform/native/payloads.ts` holds the conversions that add what Rust does not
send, such as `__kind`.

Some types need more than the derive:

- `ts-rs` reads fields and `serde` attributes, so it cannot read a handwritten
  `Serialize`. Serialize through a payload struct that borrows the value, as
  `EntryPayload` does for `Entry`.
- A field that `serde` omits when empty needs `ts(optional)`. Without it, the schema
  rejects valid payloads.
- A field whose type is private to its module needs `ts(inline)`.
- A map needs `ts(type = "Record<string, string>")`. `ts-to-zod` cannot read the
  type that `ts-rs` writes for it, and generation fails.
- A rule stricter than the Rust type uses a `ts-to-zod` tag in the field's doc
  comment, such as `@format uuid-v4`, `@format int`, or `@minLength 1`.

Only tests enable the `typescript` feature, so `ts-rs` is not compiled into the app.
`ts-to-zod` writes the schemas and needs the TypeScript 5 compiler API. An npm
override gives it that version without changing Xaga's TypeScript 7.

## Formatting

`.oxfmtrc.json` preserves the former Prettier settings, including its implicit
80-column print width. Package JSON sorting is disabled to preserve the existing
ordering. Rust manifests, icon bundles, and generated types keep their existing
formatting and are excluded. Formatting changes should be reviewed separately from behavior changes.
