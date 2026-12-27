import type { Collection } from "./domain";
import type { NavigationState } from "./types";

export const ALL_ENTITIES: Collection = { id: "__ALL__", title: "All Items" };

/** Articles that a bookmark import listed, grouped by import date. */
export const IMPORTED: Collection = { id: "__IMPORTED__", title: "Imported" };

export const TRASH: Collection = { id: "__TRASH__", title: "Trash" };

/** The article whose own items are listed: one that was opened from Favorites. */
export function favoriteArticleId(state: NavigationState): string | undefined {
  return state.isFavorite && !state.collectionId && !state.tagIds
    ? state.entryId
    : undefined;
}
