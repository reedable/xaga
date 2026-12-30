import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import {
  historyCollection,
  historyPeriodFromId,
  historyPeriodId,
} from "../readingHistory";
import { useCallback, useContext, useMemo } from "react";
import { useFavorites } from "../providers/FavoritesContext";
import { useCollectionFilter } from "./useCollectionFilter";
import { useHistoryCounts } from "../providers/HistoryCountsContext";
import { findCounts } from "../utils/collectionCounts";
import {
  favoriteReference,
  projectFavoriteTree,
} from "../utils/projectFavoriteTree";
import { favoriteKey } from "../favorites";
import { holdPlaces } from "../utils/heldOrder";
import FeedsContext from "../providers/FeedsContext";
import TopicsContext from "../providers/TopicsContext";
import SitesContext from "../providers/SitesContext";
import { useFavoriteEntries } from "./useFavoriteEntries";
import { useMissingFavorites } from "./useMissingFavorites";
import { useSmartFolders } from "../providers/SmartFoldersContext";
import { TagsContext } from "../providers/TagsContext";
import { findFavoriteTag } from "../utils/tags";
import { useTagCounts } from "../providers/TagCountsContext";
import { useFolderCounts } from "../providers/FolderCountsContext";
import {
  useLibraryMatches,
  withMatchCounts,
} from "../providers/LibraryMatchesContext";

/** The same resolved targets serve sidebar and native menu presentation. */
export function useResolvedFavorites() {
  const entries = useFavoriteEntries();
  const { tree, favorites } = useFavorites();
  const historyEnabled = useHistoryNavigation()?.enabled ?? false;
  const { countKind, heldOrder } = useCollectionFilter();
  const feeds = useContext(FeedsContext);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  if (!feeds || !topics || !sites)
    throw new Error("Favorites require collection providers");
  const feedItems = feeds.feeds;
  const topicItems = topics.topics;
  const missing = useMissingFavorites(entries, feedItems, topicItems);
  const smartFolders = useSmartFolders();
  const tagState = useContext(TagsContext);
  const tagCounts = useTagCounts();
  const historyCounts = useHistoryCounts();
  const folderCounts = useFolderCounts();
  const matches = useLibraryMatches();
  const targets = useMemo(
    () => [
      ...withMatchCounts(sites.favoriteSites ?? [], matches?.sites),
      ...smartFolders.folders.map((folder) => ({
        matchCount: matches && (matches.smartFolders.get(folder.id) ?? 0),
        __kind: "smart-folder" as const,
        id: folder.id,
        title: folder.name,
        entryCount: smartFolders.status.get(folder.id)?.entryCount ?? 0,
        // An unavailable folder has no items, so Unread and Saved hide it.
        unreadCount: smartFolders.status.get(folder.id)?.unreadCount ?? 0,
        savedCount: smartFolders.status.get(folder.id)?.savedCount ?? 0,
        countPending: !smartFolders.status.has(folder.id),
        unavailable: !!smartFolders.status.get(folder.id)?.unavailable,
      })),
      ...favorites.flatMap((favorite) => {
        const tag =
          favorite.type === "tag"
            ? findFavoriteTag(
                favorite.id,
                tagState?.tags ?? [],
                tagState?.merging
              )
            : undefined;
        // The favorite keeps its own identity while a merge resolves its name.
        return favorite.type === "tag" && tag
          ? [
              {
                __kind: "tag" as const,
                id: favorite.id,
                title: tag.title,
                entryCount: 0,
                ...findCounts(tagCounts, tag.id),
                matchCount: matches && (matches.tags.get(tag.id) ?? 0),
              },
            ]
          : [];
      }),
      ...(historyEnabled
        ? favorites.flatMap((favorite) => {
            const period =
              favorite.type === "history"
                ? historyPeriodFromId(favorite.id)
                : undefined;
            return period
              ? [
                  {
                    ...historyCollection(period, historyCounts),
                    matchCount:
                      matches &&
                      (matches.history.get(historyPeriodId(period)) ?? 0),
                  },
                ]
              : [];
          })
        : []),
      // Article favorites show no counts and contribute zero to sorting.
      ...entries.map((entry) => ({
        ...entry,
        entryCount: 0,
        unreadCount: 0,
        savedCount: 0,
      })),
      ...withMatchCounts(
        topics.favoriteTopicIds.flatMap((id) =>
          topicItems.filter((topic) => topic.id === id)
        ),
        matches?.topics
      ),
      ...withMatchCounts(
        feeds.favoriteFeedIds.flatMap((id) =>
          feedItems.filter((feed) => feed.id === id)
        ),
        matches?.feeds
      ),
    ],
    [
      entries,
      feedItems,
      feeds.favoriteFeedIds,
      topicItems,
      topics.favoriteTopicIds,
      sites.favoriteSites,
      smartFolders.folders,
      smartFolders.status,
      tagState?.tags,
      tagState?.merging,
      tagCounts,
      historyCounts,
      matches,
      favorites,
      historyEnabled,
    ]
  );
  const pending = useCallback(
    (target: (typeof missing)[number]) =>
      target.type === "feed"
        ? feeds.hasLoaded === false
        : target.type === "topic"
          ? topics.hasLoaded === false
          : target.type === "smart-folder"
            ? !smartFolders.hasLoaded
            : target.type === "tag"
              ? tagState?.hasLoaded === false
              : target.type === "site" && sites.hasLoaded === false,
    [
      feeds.hasLoaded,
      topics.hasLoaded,
      sites.hasLoaded,
      smartFolders.hasLoaded,
      tagState?.hasLoaded,
    ]
  );
  const hierarchy = useMemo(() => {
    const listed = !favorites.some(pending);
    return projectFavoriteTree(
      tree,
      listed
        ? holdPlaces(
            heldOrder,
            "favorites",
            targets,
            (target) => favoriteKey(favoriteReference(target)),
            countKind
          )
        : targets,
      countKind,
      pending,
      (target) => target.type !== "history" || historyEnabled,
      (folders, parent) =>
        holdPlaces(
          heldOrder,
          `favorites:${parent}`,
          folders,
          ({ reference }) => favoriteKey(reference),
          countKind
        ),
      (id) => ({
        ...findCounts(folderCounts, id),
        // A folder that was just added is not counted yet.
        countPending: !folderCounts?.has(id),
        matchCount: matches?.folders.get(id),
      })
    );
  }, [
    tree,
    favorites,
    targets,
    countKind,
    heldOrder,
    pending,
    historyEnabled,
    folderCounts,
    matches,
  ]);
  return { targets, missing, pending, hierarchy };
}
