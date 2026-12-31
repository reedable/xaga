import { useContext, useMemo } from "react";
import {
  ALL_ENTITIES,
  IMPORTED,
  TRASH,
  favoriteArticleId,
} from "../collections";
import { favoriteFolders, type FavoriteTarget } from "../favorites";
import { useFavorites } from "../providers/FavoritesContext";
import FeedsContext from "../providers/FeedsContext";
import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import { useNavigationState } from "../providers/NavigationContext";
import SitesContext from "../providers/SitesContext";
import { useSmartFolders } from "../providers/SmartFoldersContext";
import { TagsContext } from "../providers/TagsContext";
import TopicsContext from "../providers/TopicsContext";
import {
  historyCollection,
  historyCollectionId,
  historyPeriodOf,
} from "../readingHistory";
import type { Collection } from "../types";
import { findFavoriteTag } from "../utils/tags";
import { useEmbeddingStartupState } from "./useEmbeddingStartupState";

/** The ID that a favorite's Collection or article has on a route. */
function openedId(target: FavoriteTarget): string {
  if (target.type === "site") return target.hostname;
  return target.type === "history" ? historyCollectionId(target.id) : target.id;
}

export type OpenCollection = {
  /** Undefined while its list loads, when it is missing, and for an article or several Tags. */
  collection?: Collection;
  /** Every list that could hold what the route opens has loaded, and none does. */
  isMissing: boolean;
  /** The ID to highlight in Favorites. */
  favoriteId?: string;
  /** The ID to highlight in the Collection's own place in the Sidebar. */
  listedId?: string;
};

/**
 * Finds what the route opens: in Favorites when `isFavorite` is set, then in its own
 * place in the Sidebar.
 */
export function useOpenCollection(): OpenCollection {
  const { state } = useNavigationState();
  const { collectionId = ALL_ENTITIES.id, isFavorite, tagIds } = state;
  const articleId = favoriteArticleId(state);
  // Without the index, the Sidebar has only Feeds, History, and the fixed rows.
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { favorites, tree, hasLoaded: favoritesLoaded } = useFavorites();
  const feeds = useContext(FeedsContext);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  const tags = useContext(TagsContext);
  const { folders, hasLoaded: foldersLoaded } = useSmartFolders();
  const history = useHistoryNavigation();
  const historyEnabled = history?.enabled;
  const years = history?.years;

  return useMemo(() => {
    const favoritesReady = !indexing || favoritesLoaded !== false;
    const inFavorites = (id: string) =>
      indexing &&
      favorites.some(
        (target) =>
          openedId(target) === id && (target.type === "entry") === !!articleId
      );
    if (articleId) {
      const found = inFavorites(articleId);
      return {
        isMissing: favoritesReady && !found,
        favoriteId: found ? articleId : undefined,
      };
    }
    if (tagIds) return { isMissing: !indexing };

    // The own place of a Smart Folder or a folder is Favorites.
    const smartFolder = indexing
      ? folders.find(({ id }) => id === collectionId)
      : undefined;
    if (smartFolder)
      return {
        collection: {
          __kind: "smart-folder",
          id: smartFolder.id,
          title: smartFolder.name,
        },
        isMissing: false,
        favoriteId: smartFolder.id,
      };
    const folder = indexing
      ? favoriteFolders(tree).find(({ id }) => id === collectionId)
      : undefined;
    if (folder)
      return {
        collection: { __kind: "folder", id: folder.id, title: folder.title },
        isMissing: false,
        favoriteId: folder.id,
      };

    const period = historyEnabled ? historyPeriodOf(collectionId) : undefined;
    const listed: Collection | undefined =
      period && (period.type !== "year" || years?.includes(period.year))
        ? historyCollection(period)
        : [
            ALL_ENTITIES,
            IMPORTED,
            TRASH,
            ...(feeds?.feeds ?? []),
            ...(indexing
              ? [
                  ...(topics?.topics ?? []),
                  ...(sites?.sites ?? []),
                  ...(tags?.tags ?? []),
                ]
              : []),
          ].find(({ id }) => id === collectionId);
    if (isFavorite && !favoritesReady)
      return { collection: listed, isMissing: false };
    if (isFavorite && inFavorites(collectionId)) {
      // Favorites also keeps a Site or a year without articles, and a merged Tag.
      const tag = findFavoriteTag(
        collectionId,
        tags?.tags ?? [],
        tags?.merging
      );
      const collection =
        listed ??
        (period && historyCollection(period)) ??
        sites?.favoriteSites?.find(({ id }) => id === collectionId) ??
        (tag && { ...tag, id: collectionId });
      if (collection)
        return { collection, isMissing: false, favoriteId: collectionId };
    }
    return listed
      ? { collection: listed, isMissing: false, listedId: collectionId }
      : {
          isMissing:
            feeds?.hasLoaded !== false &&
            (!historyEnabled || !!years) &&
            (!indexing ||
              (favoritesReady &&
                topics?.hasLoaded !== false &&
                sites?.hasLoaded !== false &&
                !sites?.failed &&
                tags?.hasLoaded !== false &&
                foldersLoaded)),
        };
  }, [
    articleId,
    collectionId,
    isFavorite,
    tagIds,
    indexing,
    favorites,
    tree,
    favoritesLoaded,
    feeds,
    topics,
    sites,
    tags,
    folders,
    foldersLoaded,
    historyEnabled,
    years,
  ]);
}
