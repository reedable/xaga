//! Folders in Favorites: the items that the Collections and articles in a folder list,
//! each once, and the counts of every folder.

use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
};

use serde::Serialize;

use crate::{
    embeddings::{EmbeddingsDb, EntityCriteria, ItemRow},
    favorites::{FavoriteNode, FavoriteTarget, Favorites},
    library::{
        LibraryManifest,
        reading_history::{HistoryPeriod, visited_articles},
    },
    library_writer::LibraryWriter,
    persistence::feeds,
    site::normalize_site_hostname,
    smart_folders::{self, SmartFolderError},
    tags::Tags,
    types::{EntityFilter, Kind, ListEntity},
};

/// The articles, the unread articles, and the Saved articles and annotations in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FolderCounts {
    pub id: String,
    /// @minimum 0
    /// @format int
    pub entry_count: usize,
    /// @minimum 0
    /// @format int
    pub unread_count: usize,
    /// @minimum 0
    /// @format int
    pub saved_count: usize,
}

/// Everything in a folder at any depth. A favorite that cannot be used adds nothing.
#[derive(Default)]
pub(crate) struct Contents {
    pub(crate) id: String,
    articles: HashSet<String>,
    feeds: HashSet<String>,
    /// The articles that the Feeds' files list, once the index is known to lack them.
    feed_articles: Option<HashSet<String>>,
    topics: HashSet<String>,
    sites: HashSet<String>,
    tags: HashSet<String>,
    smart_folders: Vec<EntityCriteria>,
    visited: Option<Box<dyn Fn(&str) -> bool + Send + Sync>>,
}

impl Contents {
    /// Whether the folder lists `item`, or `None` when only the Feed files can tell.
    pub(crate) fn contain(&self, item: &ItemRow) -> Option<bool> {
        let any = |set: &HashSet<String>, ids: &[&str]| ids.iter().any(|id| set.contains(*id));
        if any(&self.tags, &item.tag_ids)
            || any(&self.topics, &item.topic_ids)
            || self.smart_folders.iter().any(|folder| folder.matches(item))
        {
            return Some(true);
        }
        if item.kind != Kind::Entry {
            return Some(false);
        }
        if self.articles.contains(item.id)
            || self
                .visited
                .as_ref()
                .is_some_and(|visited| visited(item.id))
            || (!self.sites.is_empty()
                && item
                    .hostname
                    .get_or_init(|| normalize_site_hostname(item.url))
                    .as_ref()
                    .is_some_and(|hostname| self.sites.contains(hostname.as_str())))
        {
            return Some(true);
        }
        match (&item.feed_ids, &self.feed_articles) {
            _ if self.feeds.is_empty() => Some(false),
            (Some(ids), _) => Some(any(&self.feeds, ids)),
            (None, Some(articles)) => Some(articles.contains(item.id)),
            (None, None) => None,
        }
    }
}

/// Every folder in the tree with the favorites it holds at any depth.
fn folders(nodes: &[FavoriteNode]) -> Vec<(String, Vec<FavoriteTarget>)> {
    let mut found = Vec::new();
    for node in nodes {
        if let FavoriteNode::Group { id, children, .. } = node {
            let nested = Favorites {
                favorites: children.clone(),
            };
            found.push((id.clone(), nested.targets()));
            found.extend(folders(children));
        }
    }
    found
}

/// What each folder lists, or only the folder `id`.
pub(crate) async fn read_contents(
    library: &Path,
    id: Option<&str>,
    as_of: &str,
    writer: Option<&LibraryWriter>,
) -> io::Result<Vec<Contents>> {
    let favorites = Favorites::read(library).await.map_err(io::Error::other)?;
    let folders: Vec<_> = folders(&favorites.favorites)
        .into_iter()
        .filter(|(folder, _)| id.is_none_or(|id| id == folder))
        .collect();
    let holds = |kind: fn(&FavoriteTarget) -> bool| {
        folders.iter().any(|(_, targets)| targets.iter().any(kind))
    };
    let tags = if holds(|target| matches!(target, FavoriteTarget::Tag { .. })) {
        let tags = Tags::read(library).await.map_err(io::Error::other)?;
        Some(tags.snapshot())
    } else {
        None
    };
    let smart_folders = if holds(|target| matches!(target, FavoriteTarget::SmartFolder { .. })) {
        smart_folders::list(library)
            .await
            .map_err(io::Error::other)?
            .into_iter()
            .map(|folder| (folder.id().to_owned(), folder))
            .collect::<HashMap<_, _>>()
    } else {
        HashMap::new()
    };
    let has_history = holds(|target| matches!(target, FavoriteTarget::History { .. })) && {
        let library = library.to_owned();
        tokio::task::spawn_blocking(move || LibraryManifest::read(&library))
            .await
            .map_err(io::Error::other)?
            .map_err(io::Error::other)?
            .is_some_and(|manifest| manifest.reading_history())
    };
    let mut found = Vec::new();
    for (id, targets) in folders {
        let mut contents = Contents {
            id,
            ..Contents::default()
        };
        let mut periods = Vec::new();
        for target in targets {
            match target {
                FavoriteTarget::Entry { id } => {
                    contents.articles.insert(id);
                }
                FavoriteTarget::Feed { id } => {
                    contents.feeds.insert(id);
                }
                FavoriteTarget::Topic { id } => {
                    contents.topics.insert(id);
                }
                FavoriteTarget::Site { hostname } => {
                    contents.sites.insert(hostname);
                }
                FavoriteTarget::Tag { id } => {
                    if let Some(Ok(selection)) = tags.as_ref().map(|tags| tags.select(&[id])) {
                        contents.tags.extend(selection.groups.into_iter().flatten());
                    }
                }
                FavoriteTarget::SmartFolder { id } => {
                    let Some(folder) = smart_folders.get(&id) else {
                        continue;
                    };
                    match smart_folders::resolve_criteria(library, folder.clone(), writer).await {
                        Ok(resolved) => contents.smart_folders.push(resolved.matching),
                        Err(SmartFolderError::MissingCriteria { .. }) => {}
                        Err(error) => return Err(io::Error::other(error)),
                    }
                }
                FavoriteTarget::History { id } => periods.extend(HistoryPeriod::from_id(&id)),
            }
        }
        if has_history && !periods.is_empty() {
            let visited = visited_articles(library, periods, as_of).await?;
            contents.visited = Some(Box::new(visited.matcher()));
        }
        found.push(contents);
    }
    Ok(found)
}

/// Reads which articles the Feeds list from their files, for an index that does not
/// record it yet.
pub(crate) async fn read_feed_files(
    library: &Path,
    contents: &mut [Contents],
    writer: Option<&LibraryWriter>,
) -> io::Result<()> {
    let feeds = feeds::discover_feeds(library, None, None, true, writer, "Folder membership")
        .await
        .map_err(io::Error::other)?
        .0;
    for folder in contents {
        folder.feed_articles = Some(
            feeds
                .iter()
                .filter(|feed| folder.feeds.contains(&feed.id))
                .flat_map(|feed| feed.member_ids.as_deref().into_iter().flatten().cloned())
                .collect(),
        );
    }
    Ok(())
}

/// The counts of every folder, from one pass over the index.
pub async fn count_folders(
    library: &Path,
    db: &EmbeddingsDb,
    as_of: &str,
    writer: Option<&LibraryWriter>,
) -> io::Result<Vec<FolderCounts>> {
    let mut contents = read_contents(library, None, as_of, writer).await?;
    if contents.is_empty() {
        return Ok(Vec::new());
    }
    let count = async |contents: &[Contents]| {
        let contain: Vec<_> = contents
            .iter()
            .map(|folder| |item: &ItemRow| folder.contain(item))
            .collect();
        db.count_items(&contain).await.map_err(io::Error::other)
    };
    let counts = match count(&contents).await? {
        Some(counts) => counts,
        None => {
            read_feed_files(library, &mut contents, writer).await?;
            count(&contents).await?.unwrap_or_default()
        }
    };
    Ok(contents
        .into_iter()
        .zip(counts)
        .map(|(folder, counts)| FolderCounts {
            id: folder.id,
            entry_count: counts.entry_count,
            unread_count: counts.unread_count,
            saved_count: counts.saved_count,
        })
        .collect())
}

/// The items in the folder `id`, newest first. A folder that does not exist has none.
pub async fn list_folder_entities(
    library: &Path,
    db: &EmbeddingsDb,
    id: &str,
    entity_filter: EntityFilter,
    as_of: &str,
    writer: Option<&LibraryWriter>,
) -> io::Result<Vec<ListEntity>> {
    let mut contents = read_contents(library, Some(id), as_of, writer).await?;
    if contents.is_empty() {
        return Ok(Vec::new());
    }
    let list = async |contents: &[Contents]| {
        db.list_items(entity_filter, |item| contents[0].contain(item))
            .await
            .map_err(io::Error::other)
    };
    let mut items = match list(&contents).await? {
        Some(items) => items,
        None => {
            read_feed_files(library, &mut contents, writer).await?;
            list(&contents).await?.unwrap_or_default()
        }
    };
    // Rows come in no fixed order, so order equal dates by id first.
    items.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    super::filter::sort_entities(&mut items);
    Ok(items)
}

#[cfg(test)]
mod tests;
