//! Topic membership: which Topics each Entry and annotation row belongs to.
//!
//! A row belongs to a Topic when the cosine similarity of their vectors is at least
//! the Topic's threshold. The score is computed here, once, when a row's vector is
//! written or a Topic changes, and saved in the row's `topics` column. Counts, Topic
//! lists, and Smart Folders read that column, so they never disagree about a row.
//!
//! A file in the index directory records, for each Topic, a fingerprint of the vector and
//! threshold that every row was last scored against. While Topics are loaded, a record
//! matches the loaded Topic or is absent. It is removed before rows are scored against
//! other values and written after all of them are. Recovery therefore scores rows only
//! against the Topics without a record: those that changed, and those whose scoring was
//! interrupted or missed a row.
//!
//! The records are not in the table because LanceDB updates rows in place only while the
//! `id` index covers some fragment, and an update removes the fragments it touches from
//! that index. Recording on the Topic rows made later updates move rows instead, which
//! took several times as long and slowed reads.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;

use arrow_array::{Array, FixedSizeListArray, Float32Array, ListArray, RecordBatch, StringArray};
use futures::TryStreamExt;
use lancedb::query::{ExecutableQuery, QueryBase, Select};
use sha2::{Digest, Sha256};

use super::filter;
use super::rows;
use super::{EmbeddingEntry, EmbeddingsDb, EmbeddingsError};
use crate::types::Kind;

/// The threshold of a Topic that saves none.
pub(crate) const DEFAULT_TOPIC_THRESHOLD: f32 = 0.8;

/// The similarity a row needs to belong to `topic`.
pub(crate) fn topic_threshold(topic: &crate::domain::Topic) -> f32 {
    topic.threshold.unwrap_or(DEFAULT_TOPIC_THRESHOLD)
}

/// Starts every record. Change the number when the same vectors and threshold could
/// give a different membership than before, so that every row is scored again.
const RECORD_PREFIX: &str = "scored-v1:";

/// A Topic's vector, scaled to unit length, and its threshold.
#[derive(Debug, Clone, PartialEq)]
struct ScoredTopic {
    unit: Vec<f32>,
    threshold: f32,
}

impl ScoredTopic {
    /// The record of a Topic that every row is scored against.
    fn record(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.threshold.to_le_bytes());
        for value in &self.unit {
            hash.update(value.to_le_bytes());
        }
        format!("{RECORD_PREFIX}{}", hex::encode(hash.finalize()))
    }
}

/// Every Topic that has a vector, by ID.
#[derive(Debug, Clone, Default)]
pub(crate) struct TopicScorer {
    topics: BTreeMap<String, ScoredTopic>,
}

fn unit(vector: &[f32]) -> Option<Vec<f32>> {
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    (norm > 0.0 && norm.is_finite()).then(|| vector.iter().map(|value| value / norm).collect())
}

impl TopicScorer {
    /// Records the Topic's vector and threshold. Returns whether they changed.
    pub(crate) fn set(&mut self, id: &str, vector: &[f32], threshold: f32) -> bool {
        let Some(unit) = unit(vector) else {
            return self.remove(id);
        };
        let topic = ScoredTopic { unit, threshold };
        if self.topics.get(id) == Some(&topic) {
            return false;
        }
        self.topics.insert(id.to_owned(), topic);
        true
    }

    /// Returns whether the Topic was recorded.
    pub(crate) fn remove(&mut self, id: &str) -> bool {
        self.topics.remove(id).is_some()
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        self.topics.contains_key(id)
    }

    /// Whether `record` says every row is scored against the Topic as it is loaded.
    fn is_recorded(&self, id: &str, record: &str) -> bool {
        self.topics
            .get(id)
            .is_some_and(|topic| record == topic.record())
    }

    fn passes(topic: &ScoredTopic, unit: &[f32]) -> bool {
        let similarity: f32 = topic.unit.iter().zip(unit).map(|(a, b)| a * b).sum();
        similarity >= topic.threshold
    }

    /// The IDs of the Topics `vector` belongs to, sorted.
    pub(crate) fn topics_for(&self, vector: &[f32]) -> Vec<String> {
        let Some(unit) = unit(vector) else {
            return Vec::new();
        };
        self.topics
            .iter()
            .filter(|(_, topic)| Self::passes(topic, &unit))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Whether `vector` belongs to the Topic `id`.
    fn belongs(&self, id: &str, vector: &[f32]) -> bool {
        match (self.topics.get(id), unit(vector)) {
            (Some(topic), Some(unit)) => Self::passes(topic, &unit),
            _ => false,
        }
    }
}

fn vector_at(vectors: Option<&FixedSizeListArray>, row: usize) -> Option<Vec<f32>> {
    let vectors = vectors.filter(|vectors| !vectors.is_null(row))?;
    let values = vectors.value(row);
    let values = values.as_any().downcast_ref::<Float32Array>()?;
    Some(values.iter().map(|value| value.unwrap_or(0.0)).collect())
}

fn topics_at(topics: Option<&ListArray>, row: usize) -> Vec<String> {
    let mut ids = topics
        .filter(|topics| !topics.is_null(row))
        .and_then(|topics| {
            let values = topics.value(row);
            values
                .as_any()
                .downcast_ref::<StringArray>()
                .map(|values| values.iter().flatten().map(str::to_owned).collect())
        })
        .unwrap_or_else(Vec::new);
    ids.sort();
    ids
}

/// One Entry or annotation row as membership scoring reads it.
struct ScoredRow {
    id: String,
    vector: Option<Vec<f32>>,
    topics: Vec<String>,
}

fn scored_rows(batch: &RecordBatch) -> Vec<ScoredRow> {
    let ids = batch
        .column_by_name("id")
        .and_then(|column| column.as_any().downcast_ref::<StringArray>());
    let vectors = batch
        .column_by_name("vector")
        .and_then(|column| column.as_any().downcast_ref::<FixedSizeListArray>());
    let topics = batch
        .column_by_name("topics")
        .and_then(|column| column.as_any().downcast_ref::<ListArray>());
    let Some(ids) = ids else {
        return Vec::new();
    };
    (0..batch.num_rows())
        .map(|row| ScoredRow {
            id: ids.value(row).to_owned(),
            vector: vector_at(vectors, row),
            topics: topics_at(topics, row),
        })
        .collect()
}

fn is_member_kind(kind: Kind) -> bool {
    matches!(kind, Kind::Entry | Kind::Annotation)
}

impl EmbeddingsDb {
    fn scorer(&self) -> Option<TopicScorer> {
        self.topic_scorer
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn change_scorer<T>(&self, change: impl FnOnce(&mut Option<TopicScorer>) -> T) -> T {
        change(
            &mut self
                .topic_scorer
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// Scores an Entry or annotation row being written, while Topics are loaded.
    /// A row without a vector belongs to no Topic until it has one.
    ///
    /// A row written before the Topics load keeps the Topics it carries, so this first
    /// clears every Topic's record. The next recovery then scores the row.
    pub(super) async fn assign_topics(
        &self,
        entries: &mut [EmbeddingEntry],
    ) -> Result<(), EmbeddingsError> {
        if !entries.iter().any(|entry| is_member_kind(entry.kind)) {
            return Ok(());
        }
        let scored = {
            let guard = self
                .topic_scorer
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(scorer) = guard.as_ref() {
                for entry in entries
                    .iter_mut()
                    .filter(|entry| is_member_kind(entry.kind))
                {
                    entry.topics = entry
                        .vector
                        .as_deref()
                        .map(|vector| scorer.topics_for(vector))
                        .unwrap_or_default();
                }
            }
            guard.is_some()
        };
        if !scored {
            // Records are written only once Topics are loaded, so clearing them once
            // is enough.
            self.topic_records_cleared
                .get_or_try_init(|| self.change_topic_records(BTreeMap::clear))
                .await?;
        }
        Ok(())
    }

    /// The record of each Topic, by ID. None are known when the file is missing or damaged,
    /// so every row is then scored again.
    async fn topic_records(&self) -> Result<BTreeMap<String, String>, EmbeddingsError> {
        match crate::fs::read_async(self.topic_records_path.as_ref()).await {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                log::warn!("Topic membership: the records are damaged: {error}");
                BTreeMap::new()
            })),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error.into()),
        }
    }

    /// Saves the records that `change` leaves, if it changes any.
    async fn change_topic_records(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>),
    ) -> Result<(), EmbeddingsError> {
        let saved = self.topic_records().await?;
        let mut records = saved.clone();
        change(&mut records);
        if records != saved {
            let bytes = serde_json::to_vec(&records).map_err(std::io::Error::other)?;
            self.validate_ownership()?;
            let path = self.topic_records_path.clone();
            tokio::task::spawn_blocking(move || crate::fs::write_atomic(&path, &bytes))
                .await
                .map_err(std::io::Error::other)??;
        }
        Ok(())
    }

    /// The vector of every Topic row that has one.
    async fn topic_vectors(&self) -> Result<HashMap<String, Vec<f32>>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(
                filter::kind(Kind::Topic)
                    .and(filter::has_vector())
                    .into_expr(),
            )
            .select(Select::columns(&["id", "vector"]))
            .execute()
            .await?
            .try_collect()
            .await?;
        let mut vectors = HashMap::new();
        for batch in &batches {
            for row in scored_rows(batch) {
                if let Some(vector) = row.vector {
                    vectors.insert(row.id, vector);
                }
            }
        }
        Ok(vectors)
    }

    /// Loads every Topic file in `library_dir`, with its stored vector.
    pub(crate) async fn load_library_topics(
        &self,
        library_dir: &std::path::Path,
    ) -> Result<(), EmbeddingsError> {
        let topics = crate::persistence::topics::list_topics(library_dir)
            .await
            .map_err(std::io::Error::other)?;
        self.load_topics(
            &topics
                .iter()
                .map(|topic| (topic.id.clone(), topic_threshold(topic)))
                .collect(),
        )
        .await
    }

    /// Loads every Topic in `thresholds`, the Topic files, with its stored vector.
    /// Until this runs, written rows keep the Topics they carry. Removes the
    /// record of each Topic that is gone or changed since the rows were scored.
    pub(crate) async fn load_topics(
        &self,
        thresholds: &HashMap<String, f32>,
    ) -> Result<(), EmbeddingsError> {
        let mut scorer = TopicScorer::default();
        for (id, vector) in self.topic_vectors().await? {
            if let Some(threshold) = thresholds.get(&id) {
                scorer.set(&id, &vector, *threshold);
            }
        }
        self.change_topic_records(|records| {
            records.retain(|id, record| scorer.is_recorded(id, record));
        })
        .await?;
        self.change_scorer(|current| *current = Some(scorer));
        Ok(())
    }

    /// Loads the Topic's stored vector and `threshold`. Returns whether its
    /// membership must be scored again, after removing its record.
    pub(crate) async fn set_topic(
        &self,
        id: &str,
        threshold: f32,
    ) -> Result<bool, EmbeddingsError> {
        let vector = self.find_entry_by_id(id).await?.and_then(|row| row.vector);
        let Some(mut scorer) = self.scorer() else {
            return Ok(false);
        };
        let changed = match vector {
            Some(vector) => scorer.set(id, &vector, threshold),
            None => scorer.remove(id),
        };
        if changed {
            self.remove_topic_record(id).await?;
            self.change_scorer(|current| *current = Some(scorer));
        }
        Ok(changed)
    }

    async fn remove_topic_record(&self, id: &str) -> Result<(), EmbeddingsError> {
        self.change_topic_records(|records| {
            records.remove(id);
        })
        .await
    }

    /// Forgets the Topic. Returns whether it was loaded.
    pub(crate) fn forget_topic(&self, id: &str) -> bool {
        self.change_scorer(|scorer| scorer.as_mut().is_some_and(|scorer| scorer.remove(id)))
    }

    /// Makes the rows that belong to the Topic `id` now the only rows that carry it.
    /// A Topic no longer loaded is removed from every row. Returns the rows changed.
    pub(crate) async fn rescore_topic(&self, id: &str) -> Result<usize, EmbeddingsError> {
        let Some(scorer) = self.scorer() else {
            return Ok(0);
        };
        let rows = filter::kind_in(&[Kind::Entry, Kind::Annotation]);
        let (joining, leaving): (Vec<String>, Vec<String>) = if scorer.contains(id) {
            let mut joining = Vec::new();
            let mut leaving = Vec::new();
            let mut stream = self
                .table
                .query()
                .only_if_expr(rows.into_expr())
                .select(Select::columns(&["id", "vector", "topics"]))
                .execute()
                .await?;
            while let Some(batch) = stream.try_next().await? {
                for row in scored_rows(&batch) {
                    let belongs = row
                        .vector
                        .as_deref()
                        .is_some_and(|vector| scorer.belongs(id, vector));
                    let carries = row.topics.iter().any(|topic| topic == id);
                    if belongs && !carries {
                        joining.push(row.id);
                    } else if carries && !belongs {
                        leaving.push(row.id);
                    }
                }
            }
            (joining, leaving)
        } else {
            // First, so that the Topic is scored again if it is restored.
            self.remove_topic_record(id).await?;
            let carrying = self.scan_ids(rows.and(filter::in_topic(id))).await?;
            (Vec::new(), carrying.into_iter().collect())
        };
        let join = |_: &str, topics: &[String]| -> Vec<String> {
            let mut topics = topics.to_vec();
            if !topics.iter().any(|topic| topic == id) {
                topics.push(id.to_owned());
                topics.sort();
            }
            topics
        };
        let leave = |_: &str, topics: &[String]| -> Vec<String> {
            topics
                .iter()
                .filter(|topic| *topic != id)
                .cloned()
                .collect()
        };
        let changes: [(&[String], rows::ListChange<'_>); 2] =
            [(&joining, &join), (&leaving, &leave)];
        for (ids, change) in changes {
            self.update_listed(ids, change).await?;
        }
        if let Some(topic) = scorer.topics.get(id) {
            self.change_topic_records(|records| {
                records.insert(id.to_owned(), topic.record());
            })
            .await?;
        }
        Ok(joining.len() + leaving.len())
    }

    /// Scores every Entry and annotation row against the Topics that have no record, and
    /// removes the Topics that are not loaded from every row. Reads no vector when every
    /// Topic has its record. Returns the number of rows corrected.
    pub(crate) async fn reconcile_topic_members(&self) -> Result<usize, EmbeddingsError> {
        let Some(scorer) = self.scorer() else {
            return Ok(0);
        };
        let mut recorded = self.topic_records().await?;
        recorded.retain(|id, record| scorer.is_recorded(id, record));
        let unscored = TopicScorer {
            topics: scorer
                .topics
                .iter()
                .filter(|(id, _)| !recorded.contains_key(*id))
                .map(|(id, topic)| (id.clone(), topic.clone()))
                .collect(),
        };
        log::info!(
            "Topic membership: scoring rows against {} of {} Topics",
            unscored.topics.len(),
            scorer.topics.len()
        );
        let members = filter::kind_in(&[Kind::Entry, Kind::Annotation]);
        let (rows, columns): (_, &[&str]) = if unscored.topics.is_empty() {
            (members.and(filter::in_some_topic()), &["id", "topics"])
        } else {
            (members, &["id", "vector", "topics"])
        };
        let mut expected: HashMap<String, Vec<String>> = HashMap::new();
        let mut stream = self
            .table
            .query()
            .only_if_expr(rows.into_expr())
            .select(Select::columns(columns))
            .execute()
            .await?;
        while let Some(batch) = stream.try_next().await? {
            for row in scored_rows(&batch) {
                let mut wanted = row
                    .vector
                    .as_deref()
                    .map(|vector| unscored.topics_for(vector))
                    .unwrap_or_default();
                wanted.extend(
                    row.topics
                        .iter()
                        .filter(|id| recorded.contains_key(*id))
                        .cloned(),
                );
                wanted.sort();
                if wanted != row.topics {
                    expected.insert(row.id, wanted);
                }
            }
        }
        let stale: Vec<String> = expected.keys().cloned().collect();
        let change = |id: &str, _: &[String]| expected.get(id).cloned().unwrap_or_default();
        self.update_listed(&stale, &change).await?;
        self.change_topic_records(|records| {
            let scored = unscored.topics.iter();
            records.extend(scored.map(|(id, topic)| (id.clone(), topic.record())));
        })
        .await?;
        Ok(stale.len())
    }

    async fn update_listed(
        &self,
        ids: &[String],
        change: rows::ListChange<'_>,
    ) -> Result<(), EmbeddingsError> {
        let unique: HashSet<&String> = ids.iter().collect();
        let ids: Vec<String> = unique.into_iter().cloned().collect();
        // Membership changes can cover much of the table, so each commit takes a
        // bulk batch.
        for ids in ids.chunks(rows::BULK_UPDATE_BATCH_ROWS) {
            self.validate_ownership()?;
            rows::update(
                &self.table,
                filter::kind_in(&[Kind::Entry, Kind::Annotation]).and(filter::id_in(ids)),
                &rows::RowUpdate {
                    topics: Some(change),
                    ..Default::default()
                },
                rows::BULK_UPDATE_BATCH_ROWS,
                &|| self.validate_ownership(),
            )
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector(x: f32, y: f32) -> Vec<f32> {
        let mut vector = vec![0.0; 384];
        vector[0] = x;
        vector[1] = y;
        vector
    }

    #[test]
    fn a_vector_belongs_to_each_topic_it_reaches_the_threshold_of() {
        let mut scorer = TopicScorer::default();
        scorer.set("east", &vector(1.0, 0.0), 0.8);
        scorer.set("north", &vector(0.0, 1.0), 0.8);
        scorer.set("loose", &vector(1.0, 1.0), 0.5);

        assert_eq!(scorer.topics_for(&vector(1.0, 0.1)), ["east", "loose"]);
        assert_eq!(scorer.topics_for(&vector(0.0, 2.0)), ["loose", "north"]);
        assert!(scorer.topics_for(&vector(-1.0, -1.0)).is_empty());
        assert!(scorer.topics_for(&vec![0.0; 384]).is_empty());
    }

    #[test]
    fn exactly_the_threshold_belongs() {
        let mut scorer = TopicScorer::default();
        scorer.set("t", &vector(1.0, 0.0), 1.0);
        assert_eq!(scorer.topics_for(&vector(3.0, 0.0)), ["t"]);
    }

    #[test]
    fn setting_reports_only_a_change() {
        let mut scorer = TopicScorer::default();
        assert!(scorer.set("t", &vector(1.0, 0.0), 0.8));
        assert!(!scorer.set("t", &vector(2.0, 0.0), 0.8), "same direction");
        assert!(scorer.set("t", &vector(2.0, 0.0), 0.7), "threshold moved");
        assert!(scorer.set("t", &vector(0.0, 1.0), 0.7), "vector moved");
        assert!(scorer.remove("t"));
        assert!(!scorer.remove("t"));
    }
}
