//! The All, Unread and Saved filter, which the main window's UI owns.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum CollectionFilter {
    Unread,
    Saved,
    #[default]
    All,
}
