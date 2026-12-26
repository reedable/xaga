//! Progress and time estimates for rebuilding the library index from its files.

use std::path::Path;

use serde::Serialize;
use tokio::sync::watch;

use super::EmbeddingsError;
use crate::library;

/// How far a rebuild has come. Rows come first, and make lists and counts complete.
/// Vectors follow, and make search, related items, and Topic membership complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebuildProgress {
    Rows {
        done: usize,
        total: usize,
    },
    Vectors {
        done: usize,
        total: usize,
    },
    Finished,
    /// Some records could not be read, written, or embedded.
    Incomplete,
}

/// The part of the index that a build of the whole index still has to add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildStage {
    Rows,
    Vectors,
}

impl BuildStage {
    /// The stage of a build that has not ended, or `None` if there is no such build.
    pub(crate) fn read(library_dir: &Path) -> Option<Self> {
        match std::fs::read_to_string(library::index_build_path(library_dir)) {
            Ok(stage) if stage.trim() == "vectors" => Some(Self::Vectors),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            // The build is unfinished, and its stage is not known.
            _ => Some(Self::Rows),
        }
    }

    /// Records the stage, so that a build interrupted by quitting is still reported.
    pub(crate) fn save(self, library_dir: &Path) {
        let stage = match self {
            Self::Rows => "rows",
            Self::Vectors => "vectors",
        };
        let path = library::index_build_path(library_dir);
        if let Err(error) = std::fs::write(path, stage) {
            log::warn!("index build: could not record its stage: {error}");
        }
    }

    pub(crate) fn clear(library_dir: &Path) {
        match std::fs::remove_file(library::index_build_path(library_dir)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                log::warn!("index build: could not remove its record: {error}");
            }
            _ => {}
        }
    }
}

/// A build of the whole index: the first one, or one after the index was deleted.
#[derive(Clone, Copy, Debug)]
pub struct IndexBuild {
    records: usize,
    stage: BuildStage,
}

impl IndexBuild {
    /// The part that is missing.
    pub fn stage(&self) -> BuildStage {
        self.stage
    }

    /// A build that fills an empty index from `records` files.
    pub(crate) fn new(records: usize) -> Self {
        Self {
            records,
            stage: BuildStage::Rows,
        }
    }

    /// The build that `db` still needs. An empty library needs none.
    pub async fn find_unfinished(
        library_dir: &Path,
        db: &super::EmbeddingsDb,
    ) -> Result<Option<Self>, EmbeddingsError> {
        let stage = if db.count().await? == 0 {
            BuildStage::Rows
        } else if let Some(stage) = BuildStage::read(library_dir) {
            stage
        } else {
            return Ok(None);
        };
        let records = RebuildEstimate::read(library_dir).await?.records;
        Ok((records > 0).then_some(Self { records, stage }))
    }
}

/// The embedding service's side of a rebuild's progress.
pub struct RebuildReporter(watch::Sender<RebuildProgress>);

impl RebuildReporter {
    pub(crate) fn new(build: IndexBuild) -> (Self, watch::Receiver<RebuildProgress>) {
        let total = build.records;
        let (sender, receiver) = watch::channel(match build.stage {
            BuildStage::Rows => RebuildProgress::Rows { done: 0, total },
            BuildStage::Vectors => RebuildProgress::Vectors { done: 0, total },
        });
        (Self(sender), receiver)
    }

    /// Replaces the number of rows to add, once recovery has found what is missing.
    pub(crate) fn set_row_total(&self, total: usize) {
        self.0.send_modify(|progress| {
            if let RebuildProgress::Rows { .. } = progress {
                *progress = RebuildProgress::Rows { done: 0, total };
            }
        });
    }

    pub(crate) fn record_row(&self) {
        self.0.send_modify(|progress| {
            if let RebuildProgress::Rows { done, total } = progress {
                *done = (*done + 1).min(*total);
            }
        });
    }

    pub(crate) fn start_vectors(&self, total: usize) {
        self.0
            .send_replace(RebuildProgress::Vectors { done: 0, total });
    }

    pub(crate) fn record_vector(&self) {
        self.0.send_modify(|progress| {
            if let RebuildProgress::Vectors { done, total } = progress {
                *done = (*done + 1).min(*total);
            }
        });
    }

    pub(crate) fn finish(&self, complete: bool) {
        self.0.send_replace(if complete {
            RebuildProgress::Finished
        } else {
            RebuildProgress::Incomplete
        });
    }
}

/// The size of a rebuild and about how long each stage takes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RebuildEstimate {
    /// Articles, Topics, and Feeds, including articles in Trash.
    pub records: usize,
    pub row_seconds: f64,
    pub vector_seconds: f64,
}

// Measured per 270-word article on an Apple M1 Max.
// See docs/architecture/runtime/design_scale.md#index-rebuild.
const ROW_SECONDS: f64 = 0.000_13;
const VECTOR_SECONDS: f64 = 0.062;

impl RebuildEstimate {
    fn for_records(records: usize) -> Self {
        Self {
            records,
            row_seconds: records as f64 * ROW_SECONDS,
            vector_seconds: records as f64 * VECTOR_SECONDS,
        }
    }

    /// Counts the library's files. It does not open the index, which may be damaged.
    pub async fn read(library_dir: &Path) -> Result<Self, EmbeddingsError> {
        use futures::TryStreamExt;
        let mut records = 0;
        library::check_trash_entry_roots(library_dir)?;
        for root in [library_dir.to_owned(), library::trash_dir(library_dir)] {
            records += library::scan_entry_documents(&root)
                .try_fold(0, |count, (_, selected)| async move {
                    Ok(count + usize::from(selected))
                })
                .await?;
        }
        for (directory, extension) in [
            (library::topics_dir(library_dir), "md"),
            (library::feeds_dir(library_dir), "atom"),
        ] {
            let mut files = match tokio::fs::read_dir(directory).await {
                Ok(files) => files,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            while let Some(file) = files.next_entry().await? {
                records += usize::from(file.path().extension().is_some_and(|e| e == extension));
            }
        }
        Ok(Self::for_records(records))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn estimate_counts_the_files_and_does_not_need_an_index() {
        let dir = tempfile::tempdir().unwrap();
        let empty = RebuildEstimate::read(dir.path()).await.unwrap();
        assert_eq!((empty.records, empty.row_seconds), (0, 0.0));

        let trash = library::trash_dir(dir.path());
        for path in [
            library::entry_path(dir.path(), "abcdef123456"),
            library::entry_path(&trash, "abcdef123457"),
            library::topic_path(dir.path(), "topic"),
            library::feed_path(dir.path(), "feed"),
            library::topics_dir(dir.path()).join("notes.txt"),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::create_dir_all(library::index_path(dir.path()).parent().unwrap()).unwrap();
        std::fs::write(library::index_path(dir.path()), "damaged").unwrap();
        let estimate = RebuildEstimate::read(dir.path()).await.unwrap();
        assert_eq!(estimate.records, 4);
        assert!(estimate.row_seconds > 0.0);
        assert!(estimate.vector_seconds > estimate.row_seconds);
    }
}
