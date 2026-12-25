# LanceDB filters: no query text from values

A value that Xaga stores or receives, such as a Topic or Tag ID saved in a Smart
Folder, an Entry ID or a color, cannot change the meaning of a filter on the
derived LanceDB index. Xaga never writes filter text. It builds every filter as a
DataFusion expression, a tree in which each value is a typed literal.

Code: `crates/xaga-core/src/embeddings/db/filter.rs`,
`crates/xaga-core/src/embeddings/db/rows.rs`.

## The rule

- `embeddings::db::filter` is the only place that builds a filter. Call sites
  combine its functions, such as `filter::id`, `filter::has_any_tag` and
  `filter::any`, and never write filter text or format a value into one.
- Column names come only from fixed names in that module. A caller chooses an
  ordering column with `OrderColumn`, not a string.
- A Tag list is a literal list, which also lets the LabelList index answer
  `array_has_all` and `array_has_any`. An empty `IN` list is the literal `false`.
- Queries and vector queries take the expression with `only_if_expr`, and deletes
  with `Table::delete(&Expr)`. Neither path turns the expression into text.
- Row counts use the Lance scanner with `filter_expr`, through
  `embeddings::db::rows::count`. LanceDB's `count_rows` accepts only text on a
  local table. `embeddings::db::rows::scan` uses the same scanner and `filter_expr`
  to read rows from one version of the table.
- Updates are a `merge_insert` on `id`, through `embeddings::db::rows::update`.
  It reads the matching rows with an expression filter, computes the new values
  in Rust and writes only the changed columns. LanceDB's and Lance's update
  builders accept only filter text. Runtime updates write up to 1,024 rows per
  commit and upgrade updates up to 8,192.
- One fixed text is allowed: `filter::IS_SAVED_SQL`, the expression that derives
  `is_saved` for every row in one commit, when startup adds the column to an older
  table and when an upgrade rewrites color and tags in place. It names only
  columns and constants. Deriving the column with `merge_insert` is estimated to
  take minutes at design scale; see
  [Smart Folder favorite counts](../runtime/design_scale.md#smart-folder-favorite-counts).
- Code review checks that no filter text is written outside the module. Tests may
  write fixed filter text to set up a fixture or to measure LanceDB's own update
  API.

## LanceDB findings (lancedb 0.33, Lance 9.0)

- **Parsing filter text.** Lance parses filter text with a dialect based on
  sqlparser's generic dialect. In a single-quoted string a quote is written by
  doubling it. A backslash is an ordinary character and escapes nothing.
- **Turning expressions into text is not safe.** LanceDB's `expr_to_sql_string`
  quotes string literals with sqlparser's `EscapeQuotedString`, which does not
  double a quote that follows a backslash or a quote that is already doubled.
  The ID `x\') OR true --` became `(id = 'x\') OR true --')`, and a row count
  with that text counted every row. The value `a''b` became a different value.
  LanceDB uses this conversion when a query mixes a text filter with an
  expression filter, and for queries sent to a remote server. Xaga does neither:
  it gives a query only expression filters and uses a local table.
- **Expressions are not converted.** A local query with `only_if_expr`, a delete
  with an expression and the Lance scanner's `filter_expr` evaluate the expression
  directly. LanceDB tests in `embeddings/db/tests.rs` show that a query, a row
  count, an update and a delete with each hostile value match only the row with
  that value.

## Tests

- The filter module's unit tests build every construct with ordinary values and
  the hostile values `x' OR true --`, `x\' OR true --`, `x\') OR true --` and
  `a''b`, and check that each stays one literal.
- `hostile_values_match_only_themselves_in_queries_counts_updates_and_deletes`
  runs those values against a LanceDB table.
- `a_topic_id_that_looks_like_sql_selects_only_that_topics_members` evaluates a
  Smart Folder whose saved Topic ID, for an existing Topic, looks like SQL. Topic
  IDs cannot contain a backslash, so that test uses the other values.

See also [Handling persisted content](handling_persisted_content.md).
