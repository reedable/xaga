//! The visited articles that are unread.
//!
//! Visits do not record read state, and the index does not record visits. The unread
//! articles in the index are read in batches, and only the visited ones are kept. See
//! `docs/architecture/runtime/design_scale.md`.

use std::{collections::HashSet, io, path::Path};

use crate::{
    embeddings::EmbeddingsDb,
    library::reading_history::{HistoryPeriod, VisitedArticles, visited_articles},
};

async fn unread_among(db: &EmbeddingsDb, visited: &VisitedArticles) -> io::Result<HashSet<String>> {
    db.unread_ids_where(visited.matcher())
        .await
        .map_err(io::Error::other)
}

/// How many unread articles each period lists, in the order requested, from one query.
pub async fn count_unread(
    library: &Path,
    db: &EmbeddingsDb,
    periods: Vec<HistoryPeriod>,
    as_of: &str,
) -> io::Result<Vec<usize>> {
    let visited = visited_articles(library, periods, as_of).await?;
    let unread = unread_among(db, &visited).await?;
    Ok(visited.count(Some(&unread)))
}

/// The IDs of the unread articles that were visited in a period.
pub async fn list_unread_ids(
    library: &Path,
    db: &EmbeddingsDb,
    period: HistoryPeriod,
    as_of: &str,
) -> io::Result<HashSet<String>> {
    let visited = visited_articles(library, vec![period], as_of).await?;
    unread_among(db, &visited).await
}
