# Conventional Vocabulary

Xaga uses `load` and `map` differently across layers, and defines verbs for its
derived library index.

### `load`

`load` has two established uses in Xaga:

- **Persistence:** reads raw content and constructs a typed object (read plus
  deserialize). Examples: `load_settings(path) -> UserSettings`, CLI
  `load() -> Config`, model `load(model_dir) -> Result<Self>`, and
  `load_default_embedder() -> Result<Arc<Embedder>>`.
- **Runtime or view:** makes a resource ready to use or display. Examples:
  `load_article` and `load_via_webview`.

The UI receives domain objects already, so “produces a typed object” does not
separate `load` from `read`, `list`, `find`, or `fetch` there. Failure behavior also
depends on the operation: settings loads can fall back to defaults; model loads
return `Result`.

### `map`

In the UI, `map<target>` converts a native JSON payload to a domain object, such
as `mapEntry`. The source is unambiguous there: it is the native payload.

Backend code converts several representations, such as bytes, storage records,
and domain objects. A target-only name would not identify which conversion it
performs. Use `<source>_to_<target>` for Xaga backend conversions between typed values.

`mapEntry` is a named conversion function; `entities.map(mapEntry)` uses the array’s
`map` method to apply it. The two uses do not conflict.

### Index operations

These verbs apply to the LanceDB index that Xaga derives from the library files.

- `embed` computes a vector from content with the model. Storing the vector is a
  separate `update` or `upsert`.
- `reconcile` makes derived records match their saved source, creating, updating,
  or deleting them as needed. Use `update`, `upsert`, or `delete` for an operation
  that makes only that kind of write.
- `recover` scans the whole library and reconciles every index record that differs.
- `rebuild` fills a new, empty index from the library files.
- `compact` merges table fragments without changing records.

The CLI keeps `embeddings reindex` as the name of the command that deletes the index
and rebuilds it.
