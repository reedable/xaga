//! Row counts, deletes and updates that take a [`Filter`] and never SQL text.
//! See [`super::filter`] for why no filter is converted to text.

use std::sync::Arc;

use arrow_array::builder::{ListBuilder, StringBuilder};
use arrow_array::{
    Array, ArrayRef, BooleanArray, ListArray, RecordBatch, RecordBatchIterator, RecordBatchReader,
    StringArray,
};
use arrow_schema::{Field, Schema};
use futures::TryStreamExt;
use lance::Dataset;
use lancedb::query::{ExecutableQuery, QueryBase, Select};

use super::filter::Filter;
use crate::embeddings::row::{summary_text, title_text};
use crate::types::Kind;

/// Rows a single `merge_insert` updates in a runtime write.
pub(crate) const UPDATE_BATCH_ROWS: usize = 1024;
/// Rows a single `merge_insert` updates when a write covers the whole table.
pub(crate) const BULK_UPDATE_BATCH_ROWS: usize = 8192;

/// Rows a snapshot scan decodes at a time, as LanceDB's own queries do. Lance's default,
/// 8192, holds more vectors in memory at once when the filter reads them.
const SCAN_BATCH_ROWS: usize = 1024;

/// The number of rows that match `filter`, or of every row.
pub(crate) async fn count(
    table: &lancedb::Table,
    filter: Option<Filter>,
) -> Result<usize, lancedb::Error> {
    let Some(filter) = filter else {
        return table.count_rows(None).await;
    };
    // LanceDB 0.33 accepts only SQL text in `count_rows`; the Lance scanner it
    // delegates to accepts the expression.
    let dataset = snapshot(table).await?;
    let mut scanner = dataset.scan();
    scanner.filter_expr(filter.into_expr());
    scanner
        .project::<String>(&[])
        .map_err(lance_error)?
        .with_row_id();
    Ok(scanner.count_rows().await.map_err(lance_error)? as usize)
}

/// The table version the handle reads now. Every scan of the snapshot reads that
/// version, whatever is committed in between.
pub(crate) async fn snapshot(table: &lancedb::Table) -> Result<Arc<Dataset>, lancedb::Error> {
    table
        .dataset()
        .ok_or_else(|| lancedb::Error::NotSupported {
            message: "table snapshots need a local table".into(),
        })?
        .get()
        .await
}

/// Reads `columns` of the snapshot's rows that match `filter`, or of every row.
pub(crate) async fn scan(
    snapshot: &Dataset,
    columns: &[&str],
    filter: Option<Filter>,
) -> Result<Vec<RecordBatch>, lancedb::Error> {
    read(scanner(snapshot, columns, filter)?).await
}

/// Reads at most `limit` of the rows that match `filter`, in table order, after the first `skip`.
pub(crate) async fn scan_page(
    snapshot: &Dataset,
    columns: &[&str],
    filter: Filter,
    limit: usize,
    skip: usize,
) -> Result<Vec<RecordBatch>, lancedb::Error> {
    let mut scanner = scanner(snapshot, columns, Some(filter))?;
    scanner
        .scan_in_order(true)
        .limit(Some(limit as i64), Some(skip as i64))
        .map_err(lance_error)?;
    read(scanner).await
}

fn scanner(
    snapshot: &Dataset,
    columns: &[&str],
    filter: Option<Filter>,
) -> Result<lance::dataset::scanner::Scanner, lancedb::Error> {
    let mut scanner = snapshot.scan();
    scanner.project(columns).map_err(lance_error)?;
    scanner.batch_size(SCAN_BATCH_ROWS);
    if let Some(filter) = filter {
        scanner.filter_expr(filter.into_expr());
    }
    Ok(scanner)
}

async fn read(
    scanner: lance::dataset::scanner::Scanner,
) -> Result<Vec<RecordBatch>, lancedb::Error> {
    scanner
        .try_into_stream()
        .await
        .map_err(lance_error)?
        .try_collect()
        .await
        .map_err(lance_error)
}

fn lance_error(error: lance::Error) -> lancedb::Error {
    lancedb::Error::from(error)
}

/// Deletes the rows that match `filter`.
pub(crate) async fn delete(table: &lancedb::Table, filter: Filter) -> Result<(), lancedb::Error> {
    let expr = filter.into_expr();
    table.delete(&expr).await?;
    Ok(())
}

/// Computes a row's new Tag IDs from its current ones.
pub(crate) type TagChange<'a> = &'a (dyn Fn(&[String]) -> Vec<String> + Sync);

/// Computes a row's new Feed or Topic IDs from its ID and its current ones.
pub(crate) type ListChange<'a> = &'a (dyn Fn(&str, &[String]) -> Vec<String> + Sync);

/// Computes a row's new saved title or summary from its ID and its current one.
pub(crate) type SavedTextChange<'a> = &'a (dyn Fn(&str, &str) -> String + Sync);

/// New values for the columns an update changes. Every other column keeps its
/// value. Whenever `color`, `tags` or `has_comment` changes, the row's `is_saved` is derived again,
/// in the same commit. So is the text of a changed `title` or `summary`.
#[derive(Default)]
pub(crate) struct RowUpdate<'a> {
    pub(crate) is_unread: Option<bool>,
    pub(crate) is_favorite: Option<bool>,
    pub(crate) is_trashed: Option<bool>,
    pub(crate) has_comment: Option<bool>,
    pub(crate) color: Option<&'a str>,
    pub(crate) imported_at: Option<&'a str>,
    pub(crate) tags: Option<TagChange<'a>>,
    pub(crate) feeds: Option<ListChange<'a>>,
    pub(crate) topics: Option<ListChange<'a>>,
    pub(crate) title: Option<SavedTextChange<'a>>,
    pub(crate) summary: Option<SavedTextChange<'a>>,
}

struct Current {
    id: String,
    kind: Kind,
    color: String,
    has_comment: bool,
    tags: Vec<String>,
    items: Vec<String>,
    feeds: Vec<String>,
    topics: Vec<String>,
    title: String,
    summary: String,
}

fn strings(array: Option<&StringArray>, row: usize) -> String {
    array
        .filter(|array| !array.is_null(row))
        .map(|array| array.value(row).to_owned())
        .unwrap_or_default()
}

fn list(array: Option<&ListArray>, row: usize) -> Vec<String> {
    array
        .filter(|array| !array.is_null(row))
        .and_then(|array| {
            let values = array.value(row);
            values
                .as_any()
                .downcast_ref::<StringArray>()
                .map(|values| values.iter().flatten().map(str::to_owned).collect())
        })
        .unwrap_or_default()
}

/// Updates the rows that match `filter`, `batch_rows` at a time, keyed by `id`.
/// Each batch is one `merge_insert` of only the changed columns, so vectors and
/// other columns are neither read nor rewritten. `guard` runs before each commit.
/// Returns the number of rows updated.
pub(crate) async fn update(
    table: &lancedb::Table,
    filter: Filter,
    update: &RowUpdate<'_>,
    batch_rows: usize,
    guard: &(dyn Fn() -> std::io::Result<()> + Sync),
) -> Result<usize, super::EmbeddingsError> {
    let schema = table.schema().await?;
    let has_items = schema.field_with_name("items").is_ok();
    let has_saved = schema.field_with_name("is_saved").is_ok();
    let derive_saved = has_saved
        && (update.color.is_some() || update.tags.is_some() || update.has_comment.is_some());
    let mut columns = vec!["id", "kind", "color", "tags"];
    if has_items {
        columns.push("items");
    }
    if schema.field_with_name("has_comment").is_ok() {
        columns.push("has_comment");
    }
    if update.feeds.is_some() {
        columns.push("feeds");
    }
    if update.topics.is_some() {
        columns.push("topics");
    }
    if update.title.is_some() {
        columns.push("title");
    }
    if update.summary.is_some() {
        columns.push("summary");
    }
    let mut stream = table
        .query()
        .only_if_expr(filter.into_expr())
        .select(Select::columns(&columns))
        .execute()
        .await?;
    let mut pending: Vec<Current> = Vec::new();
    let mut updated = 0;
    while let Some(batch) = stream.try_next().await? {
        let ids = batch
            .column_by_name("id")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>());
        let kinds = batch
            .column_by_name("kind")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>());
        let colors = batch
            .column_by_name("color")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>());
        let tags = batch
            .column_by_name("tags")
            .and_then(|column| column.as_any().downcast_ref::<ListArray>());
        let items = batch
            .column_by_name("items")
            .and_then(|column| column.as_any().downcast_ref::<ListArray>());
        let commented = batch
            .column_by_name("has_comment")
            .and_then(|column| column.as_any().downcast_ref::<BooleanArray>());
        let feeds = batch
            .column_by_name("feeds")
            .and_then(|column| column.as_any().downcast_ref::<ListArray>());
        let topics = batch
            .column_by_name("topics")
            .and_then(|column| column.as_any().downcast_ref::<ListArray>());
        let titles = batch
            .column_by_name("title")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>());
        let summaries = batch
            .column_by_name("summary")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>());
        let Some(ids) = ids else {
            return Err(super::EmbeddingsError::Parse("missing id column".into()));
        };
        for row in 0..batch.num_rows() {
            pending.push(Current {
                id: ids.value(row).to_owned(),
                kind: strings(kinds, row).parse().unwrap_or(Kind::Entry),
                color: strings(colors, row),
                has_comment: commented
                    .is_some_and(|values| values.is_valid(row) && values.value(row)),
                tags: list(tags, row),
                items: list(items, row),
                feeds: list(feeds, row),
                topics: list(topics, row),
                title: strings(titles, row),
                summary: strings(summaries, row),
            });
            if pending.len() >= batch_rows {
                updated += merge(table, &schema, &pending, update, derive_saved, guard).await?;
                pending.clear();
            }
        }
    }
    if !pending.is_empty() {
        updated += merge(table, &schema, &pending, update, derive_saved, guard).await?;
    }
    Ok(updated)
}

async fn merge(
    table: &lancedb::Table,
    schema: &Schema,
    rows: &[Current],
    update: &RowUpdate<'_>,
    derive_saved: bool,
    guard: &(dyn Fn() -> std::io::Result<()> + Sync),
) -> Result<usize, super::EmbeddingsError> {
    // A table with two rows for one id gets both updated from the first.
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<&Current> = rows.iter().filter(|row| seen.insert(&row.id)).collect();
    let field = |name: &str| -> Result<Field, super::EmbeddingsError> {
        Ok(schema.field_with_name(name)?.clone())
    };
    let mut fields = vec![field("id")?];
    let mut arrays: Vec<ArrayRef> = vec![Arc::new(StringArray::from(
        rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
    ))];
    let new_tags: Vec<Vec<String>> = rows
        .iter()
        .map(|row| match update.tags {
            Some(change) => change(&row.tags),
            None => row.tags.clone(),
        })
        .collect();
    let new_colors: Vec<&str> = rows
        .iter()
        .map(|row| update.color.unwrap_or(&row.color))
        .collect();
    for (name, value) in [
        ("is_unread", update.is_unread),
        (super::schema::FAVORITE_COLUMN, update.is_favorite),
        ("is_trashed", update.is_trashed),
        ("has_comment", update.has_comment),
    ] {
        if let Some(value) = value {
            fields.push(field(name)?);
            arrays.push(Arc::new(BooleanArray::from(vec![value; rows.len()])));
        }
    }
    if let Some(imported_at) = update.imported_at {
        fields.push(field("imported_at")?);
        arrays.push(Arc::new(StringArray::from(vec![imported_at; rows.len()])));
    }
    if update.color.is_some() {
        fields.push(field("color")?);
        arrays.push(Arc::new(StringArray::from(new_colors.clone())));
    }
    if update.tags.is_some() {
        fields.push(field("tags")?);
        let item = match field("tags")?.data_type() {
            arrow_schema::DataType::List(item) => item.clone(),
            _ => return Err(super::EmbeddingsError::Parse("tags is not a list".into())),
        };
        // The item field must match the table's.
        let mut builder = ListBuilder::new(StringBuilder::new()).with_field(item);
        for tags in &new_tags {
            for tag in tags {
                builder.values().append_value(tag);
            }
            builder.append(true);
        }
        arrays.push(Arc::new(builder.finish()));
    }
    for (name, change, current) in [
        (
            "feeds",
            update.feeds,
            (|row: &Current| &row.feeds) as fn(&Current) -> &Vec<String>,
        ),
        ("topics", update.topics, |row: &Current| &row.topics),
    ] {
        let Some(change) = change else { continue };
        fields.push(field(name)?);
        let item = match field(name)?.data_type() {
            arrow_schema::DataType::List(item) => item.clone(),
            _ => {
                return Err(super::EmbeddingsError::Parse(format!(
                    "{name} is not a list"
                )));
            }
        };
        let mut builder = ListBuilder::new(StringBuilder::new()).with_field(item);
        for row in &rows {
            for id in change(&row.id, current(row)) {
                builder.values().append_value(id);
            }
            builder.append(true);
        }
        arrays.push(Arc::new(builder.finish()));
    }
    if let Some(change) = update.title {
        let titles: Vec<String> = rows.iter().map(|row| change(&row.id, &row.title)).collect();
        let texts: Vec<String> = rows
            .iter()
            .zip(&titles)
            .map(|(row, title)| title_text(row.kind, title))
            .collect();
        fields.extend([field("title")?, field("title_text")?]);
        arrays.push(Arc::new(StringArray::from(titles)));
        arrays.push(Arc::new(StringArray::from(texts)));
    }
    if let Some(change) = update.summary {
        let summaries: Vec<String> = rows
            .iter()
            .map(|row| change(&row.id, &row.summary))
            .collect();
        let texts: Vec<Option<String>> = rows
            .iter()
            .zip(&summaries)
            .map(|(row, summary)| summary_text(row.kind, summary))
            .collect();
        fields.extend([field("summary")?, field("summary_text")?]);
        arrays.push(Arc::new(StringArray::from(summaries)));
        arrays.push(Arc::new(StringArray::from(texts)));
    }
    if derive_saved {
        fields.push(field("is_saved")?);
        arrays.push(Arc::new(BooleanArray::from(
            rows.iter()
                .zip(&new_colors)
                .zip(&new_tags)
                .map(|((row, color), tags)| {
                    let has_comment = update.has_comment.unwrap_or(row.has_comment);
                    crate::saved::row_is_saved(row.kind, color, has_comment, tags, &row.items)
                })
                .collect::<Vec<_>>(),
        )));
    }
    if fields.len() == 1 {
        return Ok(0);
    }
    let source = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(source.clone(), arrays)?;
    let reader: Box<dyn RecordBatchReader + Send> =
        Box::new(RecordBatchIterator::new(vec![Ok(batch)], source));
    let mut merge = table.merge_insert(&["id"]);
    merge.when_matched_update_all(None);
    guard()?;
    let result = merge.execute(reader).await?;
    Ok(result.num_updated_rows as usize)
}
