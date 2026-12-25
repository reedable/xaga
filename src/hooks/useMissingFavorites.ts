import { useMemo, useContext } from "react";
import SitesContext from "../providers/SitesContext";
import { useSmartFolders } from "../providers/SmartFoldersContext";
import { useFavorites } from "../providers/FavoritesContext";
import { TagsContext } from "../providers/TagsContext";
import { findFavoriteTag } from "../utils/tags";
import type { Entry, Feed, Topic } from "../types";

/** Shared target resolution for sidebar and responsive navigation. */
export function useMissingFavorites(
  entries: Entry[],
  feeds: Feed[],
  topics: Topic[]
) {
  const { favorites } = useFavorites();
  const sites = useContext(SitesContext);
  const smartFolders = useSmartFolders();
  const tagState = useContext(TagsContext);
  return useMemo(
    () =>
      favorites.filter((target) => {
        // A favorited Site with no current Entries remains a valid, empty Site.
        if (target.type === "history") return false;
        if (target.type === "site") return sites?.hasLoaded === false;
        if (target.type === "smart-folder")
          return !smartFolders.folders.some(
            (folder) => folder.id === target.id
          );
        if (target.type === "tag")
          return (
            tagState?.hasLoaded === false ||
            !findFavoriteTag(target.id, tagState?.tags ?? [], tagState?.merging)
          );
        const entities =
          target.type === "entry"
            ? entries
            : target.type === "feed"
              ? feeds
              : topics;
        return !entities.some((entity) => entity.id === target.id);
      }),
    [
      favorites,
      entries,
      feeds,
      topics,
      sites?.hasLoaded,
      smartFolders.folders,
      tagState,
    ]
  );
}
