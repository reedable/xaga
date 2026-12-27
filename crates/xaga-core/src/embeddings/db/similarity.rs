use super::filter::{self, Filter};
use super::rows;
use super::*;

/// Cosine distance threshold used when the caller does not specify one.
/// Cosine distance = 1 − cosine_similarity; range [0, 1] for unit vectors.
/// 0.5 corresponds to cosine similarity ≥ 0.5.
const DEFAULT_MAX_COSINE_DISTANCE: f32 = 0.5;

/// Converts `min_similarity` / `max_similarity` into a `(lower, upper)` cosine
/// distance range for use with `distance_range(lower, upper)`.
///
/// - `min_similarity` → upper bound on distance (entities must be *at most* this far)
/// - `max_similarity` → lower bound on distance (entities must be *at least* this far)
///
/// When both are `None`, the default threshold is applied as the upper bound.
fn similarity_bounds(
    min_similarity: Option<f32>,
    max_similarity: Option<f32>,
) -> (Option<f32>, Option<f32>) {
    match (min_similarity, max_similarity) {
        (None, None) => (None, Some(DEFAULT_MAX_COSINE_DISTANCE)),
        (Some(min), None) => (None, Some(1.0 - min)),
        (None, Some(max)) => (Some(1.0 - max), None),
        (Some(min), Some(max)) => (Some(1.0 - max), Some(1.0 - min)),
    }
}

impl EmbeddingsDb {
    /// Full-scan similarity search returning scores alongside entries.
    ///
    /// ANN (`nearest_to`) cannot efficiently find entities at distance ≥ N because
    /// it optimizes for the *closest* neighbors. When `max_similarity` is set we
    /// fall back to a full table scan, compute cosine similarities in Rust, and
    /// filter/sort manually.
    ///
    /// Results are returned sorted by similarity descending (most similar first).
    async fn search_scored(
        &self,
        query_vector: &[f32],
        exclude_ids: &HashSet<String>,
        min_similarity: f32,
        max_similarity: f32,
        limit: Option<usize>,
        candidates: Filter,
        trash_parent: Option<&str>,
    ) -> Result<Vec<(f32, Entry, Kind, String, String)>, EmbeddingsError> {
        use arrow_array::Array;

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(self.visible(candidates, trash_parent).into_expr())
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let query_norm: f32 = query_vector.iter().map(|x| x * x).sum::<f32>().sqrt();

        let mut scored: Vec<(f32, Entry, Kind, String, String)> = Vec::new();

        for batch in &batches {
            let Some(id_col) = batch
                .column_by_name("id")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            else {
                continue;
            };

            let Some(vec_col) = batch
                .column_by_name("vector")
                .and_then(|c| c.as_any().downcast_ref::<FixedSizeListArray>())
            else {
                continue;
            };

            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };

            for i in 0..batch.num_rows() {
                if exclude_ids.contains(id_col.value(i)) {
                    continue;
                }

                // Skip rows whose embedding hasn't been computed yet (null vector).
                if vec_col.is_null(i) {
                    continue;
                }

                let Some(vec_values) = vec_col
                    .value(i)
                    .as_any()
                    .downcast_ref::<Float32Array>()
                    .map(|a| a.iter().map(|v| v.unwrap_or(0.0)).collect::<Vec<f32>>())
                else {
                    continue;
                };

                let dot: f32 = query_vector
                    .iter()
                    .zip(vec_values.iter())
                    .map(|(a, b)| a * b)
                    .sum();

                let vec_norm: f32 = vec_values.iter().map(|x| x * x).sum::<f32>().sqrt();

                let similarity = if query_norm > 0.0 && vec_norm > 0.0 {
                    dot / (query_norm * vec_norm)
                } else {
                    0.0
                };

                if similarity >= min_similarity && similarity <= max_similarity {
                    scored.push((
                        similarity,
                        cols.summary_at(i),
                        cols.kind_at(i),
                        cols.reference_at(i),
                        cols.color_at(i),
                    ));
                }
            }
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        if let Some(n) = limit {
            scored.truncate(n);
        }

        Ok(scored)
    }

    async fn search_by_similarity(
        &self,
        query_vector: &[f32],
        exclude_ids: &HashSet<String>,
        min_similarity: f32,
        max_similarity: f32,
        limit: Option<usize>,
        candidates: Filter,
        trash_parent: Option<&str>,
    ) -> Result<Vec<EmbeddedEntry>, EmbeddingsError> {
        Ok(self
            .search_scored(
                query_vector,
                exclude_ids,
                min_similarity,
                max_similarity,
                limit,
                candidates,
                trash_parent,
            )
            .await?
            .into_iter()
            .map(|(similarity, mut entry, kind, reference, color)| {
                if !color.is_empty() {
                    entry.color = Some(color);
                }

                EmbeddedEntry {
                    entry,
                    kind,
                    similarity,
                    reference,
                }
            })
            .collect())
    }

    /// Samples up to `sample_size` entities from the corpus and returns every
    /// pairwise cosine similarity ≥ `min_similarity` between each sample entity
    /// and all other entities in the database.
    ///
    /// Uses a single full table scan for efficiency: O(sample_size × n) dot
    /// products rather than O(sample_size) full scans.
    pub async fn sample_similarities(
        &self,
        sample_size: usize,
        min_similarity: f32,
    ) -> Result<Vec<f32>, EmbeddingsError> {
        use arrow_array::Array;

        // Single full scan — collect all (id, vector) pairs.
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut all_entities: Vec<Vec<f32>> = Vec::new();

        for batch in &batches {
            let Some(vec_col) = batch
                .column_by_name("vector")
                .and_then(|c| c.as_any().downcast_ref::<FixedSizeListArray>())
            else {
                continue;
            };

            for i in 0..batch.num_rows() {
                // Skip rows whose embedding hasn't been computed yet (null vector).
                if vec_col.is_null(i) {
                    continue;
                }

                let Some(vec_values) = vec_col
                    .value(i)
                    .as_any()
                    .downcast_ref::<Float32Array>()
                    .map(|a| a.iter().map(|v| v.unwrap_or(0.0)).collect::<Vec<f32>>())
                else {
                    continue;
                };

                all_entities.push(vec_values);
            }
        }

        let n = all_entities.len();

        if n < 2 {
            return Ok(vec![]);
        }

        // Stride-based sample: spread evenly across the corpus.
        let sample_indices: Vec<usize> = if n <= sample_size {
            (0..n).collect()
        } else {
            let stride = n / sample_size;
            (0..sample_size).map(|i| i * stride).collect()
        };

        // Pre-compute norms once.
        let norms: Vec<f32> = all_entities
            .iter()
            .map(|v| v.iter().map(|x| x * x).sum::<f32>().sqrt())
            .collect();

        let mut scores: Vec<f32> = Vec::new();

        for &si in &sample_indices {
            let query_norm = norms[si];

            if query_norm == 0.0 {
                continue;
            }

            let qv = &all_entities[si];

            for j in 0..n {
                if j == si {
                    continue;
                }

                let vec_norm = norms[j];

                if vec_norm == 0.0 {
                    continue;
                }

                let tv = &all_entities[j];
                let dot: f32 = qv.iter().zip(tv.iter()).map(|(a, b)| a * b).sum();
                let sim = dot / (query_norm * vec_norm);

                if sim >= min_similarity {
                    scores.push(sim);
                }
            }
        }

        Ok(scores)
    }

    /// Returns entities whose vectors are most similar to the entity identified by
    /// `id`, excluding that entity itself.
    ///
    /// - `limit`: cap on results; `None` returns all matches above the threshold.
    /// - `min_similarity`: cosine similarity floor in [0, 1]; `None` uses
    ///   `DEFAULT_MAX_COSINE_DISTANCE` (0.5 similarity).
    /// - `row_kinds`: only rows of these kinds are candidates, so the limit applies
    ///   after the exclusion; `None` searches every kind.
    pub(crate) async fn search_related(
        &self,
        id: &str,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
        row_kinds: Option<&[Kind]>,
    ) -> Result<Vec<EmbeddedEntry>, EmbeddingsError> {
        self.search_related_if_available(id, limit, min_similarity, max_similarity, row_kinds)
            .await?
            .ok_or_else(|| EmbeddingsError::LanceDb(format!("id not found: {id}")))
    }

    pub(crate) async fn search_related_if_available(
        &self,
        id: &str,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
        row_kinds: Option<&[Kind]>,
    ) -> Result<Option<Vec<EmbeddedEntry>>, EmbeddingsError> {
        self.search_related_matching(id, limit, min_similarity, max_similarity, row_kinds, None)
            .await
    }

    /// Like `search_related_if_available`, searching only the rows that also match
    /// `criteria`.
    pub(crate) async fn search_related_matching(
        &self,
        id: &str,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
        row_kinds: Option<&[Kind]>,
        criteria: Option<&EntityCriteria>,
    ) -> Result<Option<Vec<EmbeddedEntry>>, EmbeddingsError> {
        use arrow_array::Array as _;

        let mut matching = row_kinds
            .map(filter::kind_in)
            .unwrap_or_else(filter::all_rows);
        if let Some(criteria) = criteria {
            matching = matching.and(self.criteria_filter(criteria)?);
        }

        // 1. Fetch the query vector for this id.
        let rows: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(filter::id(id).into_expr())
            .limit(1)
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let trash_parent = rows
            .iter()
            .any(|batch| {
                batch
                    .column_by_name("is_trashed")
                    .and_then(|column| column.as_any().downcast_ref::<BooleanArray>())
                    .is_some_and(|column| {
                        !column.is_empty() && !column.is_null(0) && column.value(0)
                    })
            })
            .then_some(id);
        let query_vector = rows.iter().find_map(|b| {
            let col = b.column_by_name("vector")?;
            let list = col.as_any().downcast_ref::<FixedSizeListArray>()?;
            // A pending (null-vector) query row has no usable vector to search by.
            if list.is_null(0) {
                return None;
            }
            let values = list
                .value(0)
                .as_any()
                .downcast_ref::<Float32Array>()?
                .iter()
                .map(|v| v.unwrap_or(0.0))
                .collect::<Vec<f32>>();
            Some(values)
        });
        let Some(query_vector) = query_vector else {
            return Ok(None);
        };

        // 2. Search, excluding the entity itself.
        if max_similarity.is_some() {
            let exclude = HashSet::from([id.to_string()]);

            return self
                .search_by_similarity(
                    &query_vector,
                    &exclude,
                    min_similarity.unwrap_or(f32::NEG_INFINITY),
                    max_similarity.unwrap(),
                    limit,
                    matching,
                    trash_parent,
                )
                .await
                .map(Some);
        }

        let candidates = self.visible(
            filter::not_id(id).and(matching).and(filter::has_vector()),
            trash_parent,
        );
        let effective_limit = match (limit, row_kinds.is_some() || criteria.is_some()) {
            (Some(n), _) => n,
            (None, true) => rows::count(&self.table, Some(candidates.clone()))
                .await
                .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?,
            (None, false) => self.count().await?.saturating_sub(1),
        };
        if limit.is_none() && effective_limit == 0 {
            return Ok(Some(Vec::new()));
        }

        let (_, upper_distance) = similarity_bounds(min_similarity, max_similarity);

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .nearest_to(query_vector)
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?
            .bypass_vector_index()
            .distance_type(DistanceType::Cosine)
            .distance_range(None, upper_distance)
            .only_if_expr(candidates.into_expr())
            .limit(effective_limit)
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut results = Vec::new();

        for batch in &batches {
            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };

            let distances = batch
                .column_by_name("_distance")
                .and_then(|c| c.as_any().downcast_ref::<Float32Array>());

            for i in 0..batch.num_rows() {
                let mut entry = cols.summary_at(i);
                let color = cols.color_at(i);

                if !color.is_empty() {
                    entry.color = Some(color);
                }

                let similarity = distances.map_or(0.0, |d| 1.0 - d.value(i));

                results.push(EmbeddedEntry {
                    entry,
                    kind: cols.kind_at(i),
                    similarity,
                    reference: cols.reference_at(i),
                });
            }
        }

        Ok(Some(results))
    }

    /// The Entries and annotations outside Trash that belong to the Topic `id`, and
    /// match `criteria` when given, most similar to the Topic first. Membership is
    /// read from the `topics` column; the similarity only orders the rows.
    pub(crate) async fn topic_members(
        &self,
        id: &str,
        criteria: Option<&EntityCriteria>,
    ) -> Result<Vec<EmbeddedEntry>, EmbeddingsError> {
        let mut matching =
            filter::kind_in(&[Kind::Entry, Kind::Annotation]).and(filter::in_topic(id));
        if let Some(criteria) = criteria {
            matching = matching.and(self.criteria_filter(criteria)?);
        }
        let members = self.visible(matching.and(filter::has_vector()), None);
        let count = rows::count(&self.table, Some(members.clone()))
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let Some(topic_vector) = self.find_entry_by_id(id).await?.and_then(|row| row.vector) else {
            return Ok(Vec::new());
        };
        // An exact search, filtered before it runs and limited to every member, so
        // the order never drops one.
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .nearest_to(topic_vector)
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?
            .bypass_vector_index()
            .distance_type(DistanceType::Cosine)
            .only_if_expr(members.into_expr())
            .limit(count)
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        let mut results = Vec::new();
        for batch in &batches {
            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };
            let distances = batch
                .column_by_name("_distance")
                .and_then(|c| c.as_any().downcast_ref::<Float32Array>());
            for i in 0..batch.num_rows() {
                let mut entry = cols.summary_at(i);
                let color = cols.color_at(i);
                if !color.is_empty() {
                    entry.color = Some(color);
                }
                results.push(EmbeddedEntry {
                    entry,
                    kind: cols.kind_at(i),
                    similarity: distances.map_or(0.0, |d| 1.0 - d.value(i)),
                    reference: cols.reference_at(i),
                });
            }
        }
        Ok(results)
    }

    /// Returns entities whose vectors are most similar to the given query vector.
    /// Unlike `search_related`, no ID lookup is performed and nothing is excluded.
    pub(crate) async fn search_by_vector(
        &self,
        query_vector: Vec<f32>,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
        row_kind: Option<Kind>,
    ) -> Result<Vec<EmbeddedEntry>, EmbeddingsError> {
        if max_similarity.is_some() {
            let exclude = HashSet::new();

            return self
                .search_by_similarity(
                    &query_vector,
                    &exclude,
                    min_similarity.unwrap_or(f32::NEG_INFINITY),
                    max_similarity.unwrap(),
                    limit,
                    row_kind.map(filter::kind).unwrap_or_else(filter::all_rows),
                    None,
                )
                .await;
        }

        let effective_limit = match limit {
            Some(n) => n,
            None => self.count().await?,
        };

        let (_, upper_distance) = similarity_bounds(min_similarity, max_similarity);

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .nearest_to(query_vector)
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?
            .bypass_vector_index()
            .distance_type(DistanceType::Cosine)
            .distance_range(None, upper_distance)
            .only_if_expr(
                self.visible(
                    row_kind
                        .map(filter::kind)
                        .unwrap_or_else(filter::all_rows)
                        .and(filter::has_vector()),
                    None,
                )
                .into_expr(),
            )
            .limit(effective_limit)
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut results = Vec::new();

        for batch in &batches {
            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };

            let distances = batch
                .column_by_name("_distance")
                .and_then(|c| c.as_any().downcast_ref::<Float32Array>());

            for i in 0..batch.num_rows() {
                let mut entry = cols.summary_at(i);
                let color = cols.color_at(i);

                if !color.is_empty() {
                    entry.color = Some(color);
                }

                let similarity = distances.map_or(0.0, |d| 1.0 - d.value(i));

                results.push(EmbeddedEntry {
                    entry,
                    kind: cols.kind_at(i),
                    similarity,
                    reference: cols.reference_at(i),
                });
            }
        }

        Ok(results)
    }
}
