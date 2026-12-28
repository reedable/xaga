//! Every LanceDB filter that Xaga applies is built here, as a DataFusion
//! expression, and is never written as SQL text. Values stay literals in the
//! expression, so no value can change what a filter selects. Column names are
//! fixed in this module.
//!
//! LanceDB's own conversion of an expression to SQL text quotes values in a way
//! its SQL parser reads differently, so expressions are never converted to text:
//! queries, vector queries and deletes take them directly, row counts run them
//! through the Lance scanner, and updates replace rows by `merge_insert`.

use datafusion_common::ScalarValue;
use datafusion_expr::{Expr, col, lit};
use datafusion_functions::expr_fn::{coalesce, contains, lower};
use datafusion_functions_nested::expr_fn::{array_has_all, array_has_any, array_length};

use super::schema::FAVORITE_COLUMN;
use crate::types::Kind;

/// A LanceDB filter, built only by this module.
#[derive(Debug, Clone)]
pub(crate) struct Filter(Expr);

impl Filter {
    pub(super) fn into_expr(self) -> Expr {
        self.0
    }

    pub(crate) fn and(self, other: Filter) -> Filter {
        Filter(self.0.and(other.0))
    }

    pub(crate) fn or(self, other: Filter) -> Filter {
        Filter(self.0.or(other.0))
    }
}

/// Every row.
pub(crate) fn all_rows() -> Filter {
    Filter(lit(true))
}

/// Rows that match every filter; every row when `filters` is empty.
pub(crate) fn all(filters: impl IntoIterator<Item = Filter>) -> Filter {
    filters
        .into_iter()
        .reduce(Filter::and)
        .unwrap_or_else(all_rows)
}

/// Rows that match at least one filter; no row when `filters` is empty.
pub(crate) fn any(filters: impl IntoIterator<Item = Filter>) -> Filter {
    filters
        .into_iter()
        .reduce(Filter::or)
        .unwrap_or(Filter(lit(false)))
}

fn utf8_list(values: impl IntoIterator<Item = impl Into<String>>) -> Expr {
    let values: Vec<ScalarValue> = values
        .into_iter()
        .map(|value| ScalarValue::Utf8(Some(value.into())))
        .collect();
    // A literal list, which Lance's label-list index recognizes.
    lit(ScalarValue::List(ScalarValue::new_list_nullable(
        &values,
        &arrow_schema::DataType::Utf8,
    )))
}

fn utf8_in(column: &str, values: impl IntoIterator<Item = impl Into<String>>) -> Filter {
    let values: Vec<Expr> = values.into_iter().map(|value| lit(value.into())).collect();
    if values.is_empty() {
        return Filter(lit(false));
    }
    Filter(col(column).in_list(values, false))
}

pub(crate) fn kind(kind: Kind) -> Filter {
    Filter(col("kind").eq(lit(kind.as_str())))
}

pub(crate) fn kind_in(kinds: &[Kind]) -> Filter {
    utf8_in("kind", kinds.iter().map(Kind::as_str))
}

pub(crate) fn id(id: &str) -> Filter {
    Filter(col("id").eq(lit(id)))
}

pub(crate) fn not_id(id: &str) -> Filter {
    Filter(col("id").not_eq(lit(id)))
}

pub(crate) fn id_in(ids: &[String]) -> Filter {
    utf8_in("id", ids.iter().cloned())
}

pub(crate) fn reference(id: &str) -> Filter {
    Filter(col("reference").eq(lit(id)))
}

pub(crate) fn reference_in(ids: &[String]) -> Filter {
    utf8_in("reference", ids.iter().cloned())
}

/// Rows whose `column` sorts after `value`. `column` is `id` or `reference`.
pub(crate) fn after(column: OrderColumn, value: &str) -> Filter {
    Filter(col(column.name()).gt(lit(value)))
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum OrderColumn {
    Id,
    Reference,
}

impl OrderColumn {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Reference => "reference",
        }
    }
}

pub(crate) fn is_unread(value: bool) -> Filter {
    Filter(col("is_unread").eq(lit(value)))
}

pub(crate) fn is_favorite(value: bool) -> Filter {
    Filter(col(FAVORITE_COLUMN).eq(lit(value)))
}

pub(crate) fn is_trashed() -> Filter {
    Filter(col("is_trashed").eq(lit(true)))
}

/// Rows not in Trash; a missing value reads as not in Trash.
pub(crate) fn is_live() -> Filter {
    Filter(
        col("is_trashed")
            .eq(lit(false))
            .or(col("is_trashed").is_null()),
    )
}

/// Rows whose Trash state differs from `trashed`.
pub(crate) fn trash_differs(trashed: bool) -> Filter {
    Filter(coalesce(vec![col("is_trashed"), lit(false)]).not_eq(lit(trashed)))
}

pub(crate) fn is_saved_column() -> Filter {
    Filter(col("is_saved").eq(lit(true)))
}

/// The value of `is_saved` for every row, as LanceDB SQL. It is fixed text that
/// names only columns and constants, never a value, so no stored or caller value can
/// enter it. It derives a whole column in one commit when a table gains `is_saved`
/// or an upgrade rewrites color and tags in place; a `merge_insert` of every row
/// took minutes at design scale.
pub(crate) const IS_SAVED_SQL: &str = "coalesce(kind = 'annotation' OR color != '' \
     OR has_comment OR array_length(tags) > 0 OR array_length(items) > 0, false)";

/// Saved rows of `kind`, or of every kind, derived from `color`, `tags` and
/// `items`, for a table without a derived `is_saved`. Such a table is older than
/// `has_comment`, so an article Saved only for its comment is not found.
pub(crate) fn saved_derived(kind_filter: Option<Kind>) -> Filter {
    let entry = Filter(
        col("color")
            .not_eq(lit(""))
            .or(array_length(col("tags")).gt(lit(0u64)))
            .or(array_length(col("items")).gt(lit(0u64))),
    );
    match kind_filter {
        None => kind(Kind::Annotation).or(entry),
        Some(Kind::Annotation) => Filter(lit(crate::saved::ANNOTATION_IS_SAVED)),
        Some(_) => entry,
    }
}

/// Entries that a bookmark import listed. A missing date reads as not imported.
pub(crate) fn is_imported() -> Filter {
    Filter(col("imported_at").not_eq(lit("")))
}

/// Article rows recorded as having a comment.
pub(crate) fn has_comment() -> Filter {
    Filter(col("has_comment").eq(lit(true)))
}

pub(crate) fn has_color() -> Filter {
    Filter(col("color").not_eq(lit("")))
}

pub(crate) fn color_in(colors: &[String]) -> Filter {
    utf8_in("color", colors.iter().cloned())
}

pub(crate) fn has_tags() -> Filter {
    Filter(array_length(col("tags")).gt(lit(0u64)))
}

/// Rows that carry every Tag in `ids`.
pub(crate) fn has_all_tags(ids: &[String]) -> Filter {
    Filter(array_has_all(col("tags"), utf8_list(ids.iter().cloned())))
}

/// Rows that carry at least one Tag in `ids`.
pub(crate) fn has_any_tag(ids: &[String]) -> Filter {
    if ids.is_empty() {
        return Filter(lit(false));
    }
    Filter(array_has_any(col("tags"), utf8_list(ids.iter().cloned())))
}

/// Rows whose `.atom` membership includes the Feed `id`.
pub(crate) fn in_feed(id: &str) -> Filter {
    Filter(datafusion_functions_nested::expr_fn::array_has(
        col("feeds"),
        lit(id),
    ))
}

/// Rows that belong to the Topic `id`.
pub(crate) fn in_topic(id: &str) -> Filter {
    Filter(datafusion_functions_nested::expr_fn::array_has(
        col("topics"),
        lit(id),
    ))
}

/// Rows that belong to any of the Topics `ids`.
pub(crate) fn in_any_topic(ids: &[String]) -> Filter {
    if ids.is_empty() {
        return Filter(lit(false));
    }
    Filter(array_has_any(col("topics"), utf8_list(ids.iter().cloned())))
}

/// Rows that belong to some Topic.
pub(crate) fn in_some_topic() -> Filter {
    Filter(datafusion_functions_nested::expr_fn::cardinality(col("topics")).gt(lit(0u64)))
}

/// Rows whose title, URL, or summary contains `lowercase_text`, ignoring case. An
/// annotation is found by its own text, not its article's, so only its title counts.
/// Titles and Feed descriptions match as the user sees them. A table opened read-only can
/// predate the columns with that text, or have rows without it, and matches the saved form.
pub(crate) fn contains_text(lowercase_text: &str, has_text_columns: bool) -> Filter {
    let has = |column: &str| {
        let text = match column {
            "title" if has_text_columns => coalesce(vec![col("title_text"), col("title")]),
            "summary" if has_text_columns => coalesce(vec![col("summary_text"), col("summary")]),
            _ => col(column),
        };
        Filter(contains(lower(text), lit(lowercase_text)))
    };
    let article = Filter(col("kind").not_eq(lit(Kind::Annotation.as_str())));
    has("title").or(article.and(has("source").or(has("summary"))))
}

pub(crate) fn has_vector() -> Filter {
    Filter(col("vector").is_not_null())
}

pub(crate) fn lacks_vector() -> Filter {
    Filter(col("vector").is_null())
}

pub(crate) fn has_legacy_tag(tag: &str) -> Filter {
    Filter(datafusion_functions_nested::expr_fn::array_has(
        col("tags"),
        lit(tag),
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use datafusion_common::tree_node::{TreeNode, TreeNodeRecursion};
    use std::collections::BTreeSet;

    /// Values that end a quoted SQL literal and add a condition when written into
    /// text, by either quoting convention.
    pub(crate) const HOSTILE: [&str; 4] = [
        "x' OR true --",
        "x\\' OR true --",
        "x\\') OR true --",
        "a''b",
    ];

    /// The string literals and column names in `filter`.
    fn parts(filter: &Filter) -> (Vec<String>, BTreeSet<String>) {
        let (mut literals, mut columns) = (Vec::new(), BTreeSet::new());
        filter
            .0
            .apply(|expr| {
                match expr {
                    Expr::Literal(ScalarValue::Utf8(Some(value)), _) => {
                        literals.push(value.clone())
                    }
                    Expr::Literal(ScalarValue::List(list), _) => {
                        let values = list.values();
                        for index in 0..values.len() {
                            if let Ok(ScalarValue::Utf8(Some(value))) =
                                ScalarValue::try_from_array(values.as_ref(), index)
                            {
                                literals.push(value);
                            }
                        }
                    }
                    Expr::Column(column) => {
                        columns.insert(column.name.clone());
                    }
                    _ => {}
                }
                Ok(TreeNodeRecursion::Continue)
            })
            .unwrap();
        (literals, columns)
    }

    #[test]
    fn every_value_stays_one_literal_and_columns_are_fixed() {
        for value in HOSTILE {
            let values = vec![value.to_owned(), "plain".to_owned()];
            for (filter, column) in [
                (id(value), "id"),
                (not_id(value), "id"),
                (reference(value), "reference"),
                (after(OrderColumn::Id, value), "id"),
                (after(OrderColumn::Reference, value), "reference"),
                (has_legacy_tag(value), "tags"),
            ] {
                let (literals, columns) = parts(&filter);
                assert_eq!(literals, [value], "{filter:?}");
                assert_eq!(columns, BTreeSet::from([column.to_owned()]), "{filter:?}");
            }
            for (filter, column) in [
                (id_in(&values), "id"),
                (reference_in(&values), "reference"),
                (color_in(&values), "color"),
                (has_all_tags(&values), "tags"),
                (has_any_tag(&values), "tags"),
            ] {
                let (literals, columns) = parts(&filter);
                assert_eq!(literals, values, "{filter:?}");
                assert_eq!(columns, BTreeSet::from([column.to_owned()]), "{filter:?}");
            }
        }
    }

    #[test]
    fn combinators_keep_every_part_and_handle_empty_input() {
        let combined = all([id("a"), reference("b")]).or(any([kind(Kind::Entry)]));
        let (literals, columns) = parts(&combined);
        assert_eq!(literals, ["a", "b", "entry"]);
        assert_eq!(
            columns,
            BTreeSet::from(["id".into(), "reference".into(), "kind".into()])
        );
        assert_eq!(all([]).0, lit(true));
        assert_eq!(any([]).0, lit(false));
        assert_eq!(id_in(&[]).0, lit(false));
        assert_eq!(color_in(&[]).0, lit(false));
        assert_eq!(has_any_tag(&[]).0, lit(false));
    }

    #[test]
    fn state_filters_compare_fixed_columns_with_typed_values() {
        for (filter, column) in [
            (is_unread(true), "is_unread"),
            (is_favorite(false), FAVORITE_COLUMN),
            (is_trashed(), "is_trashed"),
            (is_live(), "is_trashed"),
            (trash_differs(true), "is_trashed"),
            (is_saved_column(), "is_saved"),
            (has_comment(), "has_comment"),
            (has_color(), "color"),
            (is_imported(), "imported_at"),
            (has_tags(), "tags"),
            (has_vector(), "vector"),
        ] {
            let (literals, columns) = parts(&filter);
            assert!(literals.iter().all(String::is_empty), "{filter:?}");
            assert_eq!(columns, BTreeSet::from([column.to_owned()]), "{filter:?}");
        }
        assert_eq!(
            parts(&kind_in(&[Kind::Entry, Kind::Annotation])).0,
            ["entry", "annotation"]
        );
        assert_eq!(
            parts(&saved_derived(None)).1,
            BTreeSet::from(["kind".into(), "color".into(), "tags".into(), "items".into()])
        );
        assert_eq!(saved_derived(Some(Kind::Annotation)).0, lit(true));
    }

    #[test]
    fn tag_lists_are_literal_lists_the_label_index_recognizes() {
        for filter in [has_all_tags(&["t".into()]), has_any_tag(&["t".into()])] {
            let Expr::ScalarFunction(function) = &filter.0 else {
                panic!("{filter:?}");
            };
            assert!(
                matches!(&function.args[1], Expr::Literal(ScalarValue::List(_), _)),
                "{filter:?}"
            );
        }
    }
}
