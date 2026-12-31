mod status;
pub use status::{EmbeddingStartupState, EmbeddingStartupStatus};
pub(crate) mod db;
pub mod model;
pub(crate) mod pipeline;
mod rebuild;
pub(crate) mod row;
pub(crate) mod service;

// ── Error ─────────────────────────────────────────────────────────────────────

use thiserror::Error;

#[derive(Debug, Error)]
pub enum EmbeddingsError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Model download failed: {0}")]
    ModelDownload(String),
    #[error("Model error: {0}")]
    Model(String),
    #[error("Installed model file {filename} failed verification: {detail} — refusing to load")]
    InvalidModelFile { filename: String, detail: String },
    #[error("Tokenization error: {0}")]
    Tokenize(String),
    #[error("LanceDB error: {0}")]
    LanceDb(String),
    #[error("Arrow error: {0}")]
    Arrow(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Parse error: {0}")]
    Parse(String),
}

impl EmbeddingsError {
    // Stable code the UI matches on — generated into the UI's `ERROR_CODE`.
    crate::error_codes! {
        pub,
        EmbeddingsError::Io(_) => "embeddings:io",
        EmbeddingsError::ModelDownload(_) => "embeddings:model-download",
        EmbeddingsError::Model(_) | EmbeddingsError::InvalidModelFile { .. } => "embeddings:model",
        EmbeddingsError::Tokenize(_) => "embeddings:tokenize",
        EmbeddingsError::LanceDb(_) => "embeddings:lancedb",
        EmbeddingsError::Arrow(_) => "embeddings:arrow",
        EmbeddingsError::Json(_) => "embeddings:json",
        EmbeddingsError::Parse(_) => "embeddings:parse",
    }

    /// User-safe message. Full detail stays in `Display`.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            EmbeddingsError::Io(_) => "Couldn't read or write search data.",
            EmbeddingsError::ModelDownload(_) => "Couldn't download the search model.",
            EmbeddingsError::Model(_) | EmbeddingsError::InvalidModelFile { .. } => {
                "The search model failed."
            }
            EmbeddingsError::Tokenize(_) => "Couldn't process text for search.",
            EmbeddingsError::LanceDb(_) | EmbeddingsError::Arrow(_) => {
                "The search database failed."
            }
            EmbeddingsError::Json(_) | EmbeddingsError::Parse(_) => "Couldn't process search data.",
        }
    }
}

impl From<lancedb::Error> for EmbeddingsError {
    fn from(e: lancedb::Error) -> Self {
        EmbeddingsError::LanceDb(e.to_string())
    }
}

impl From<arrow_schema::ArrowError> for EmbeddingsError {
    fn from(e: arrow_schema::ArrowError) -> Self {
        EmbeddingsError::Arrow(e.to_string())
    }
}

// ── Re-exports ────────────────────────────────────────────────────────────────

pub use db::{AllEntitiesCounts, EmbeddingsDb, TagCounts};
pub(crate) use db::{
    EmbeddingEntry, EntityCriteria, IndexedRow, ItemRow, PendingRow, TagMatch, topic_threshold,
};
pub use model::{Embedder, load_default_embedder, model_present};
#[cfg(test)]
pub(crate) use pipeline::reconcile_entry;
pub use pipeline::upsert_topic_row;
pub(crate) use rebuild::RebuildReporter;
pub use rebuild::{BuildStage, IndexBuild, RebuildEstimate, RebuildProgress};
pub use service::{
    EmbeddingService, EntityRef, INDEX_BATCH_SIZE, Message, Payload, Recovery, ShutdownReason,
    StatePatch, Tier,
};
