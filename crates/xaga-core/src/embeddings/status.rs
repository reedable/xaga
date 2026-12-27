use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Default)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingStartupState {
    #[default]
    Loading,
    AwaitingLibraryChoice,
    Missing,
    Disabled,
    Downloading,
    Validating,
    Installing,
    DownloadFailed,
    DownloadBusy,
    Initializing,
    InvalidRemoved,
    InvalidBusy,
    InvalidRetained,
    InvalidReplaced,
    Available,
    Unavailable,
}

/// Snapshot and event payload use the same status, including late subscribers.
#[derive(Clone, Debug, Default, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingStartupStatus {
    #[cfg_attr(feature = "typescript", ts(inline))]
    pub state: EmbeddingStartupState,
    pub filename: Option<String>,
    pub bytes_received: u64,
    pub total_bytes: Option<u64>,
    pub error: Option<String>,
    pub diagnostic_id: Option<String>,
}

impl From<EmbeddingStartupState> for EmbeddingStartupStatus {
    fn from(state: EmbeddingStartupState) -> Self {
        Self {
            state,
            ..Self::default()
        }
    }
}
