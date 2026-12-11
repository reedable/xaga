# Xaga code visibility

See [Layer Ownership](../../architecture/runtime/layer_ownership.md#api-boundaries)
for the Xaga interfaces each layer can use.

## Rust layer (`crates/xaga-core`, `crates/xaga-cli`, `src-tauri`)

Keep `xaga-core`'s public API limited to items used by its consumer crates,
including `xaga-cli` and `src-tauri`. For examples of explicit public re-exports,
see
[`types.rs`](../../../crates/xaga-core/src/types.rs) and
[`embeddings/mod.rs`](../../../crates/xaga-core/src/embeddings/mod.rs).

## TypeScript layer (`src` and `src/platform`)

Xaga uses direct imports. Do not add broad `index.ts` re-export files.

## Operating checklist

Review every new public item against the Xaga layer that consumes it. For
changes to `Platform`, check the callers and implementations of each new method.
