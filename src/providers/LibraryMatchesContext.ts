import { createContext, useContext, useMemo } from "react";
import type { LibraryMatches } from "../libraryFilter";

/** Undefined while no library filter applies, or until its matches are read. */
export const LibraryMatchesContext = createContext<LibraryMatches | undefined>(
  undefined
);

/** Set while the current library filter has no matches because reading them failed. */
export const LibraryMatchesErrorContext = createContext<
  { retry: () => void } | undefined
>(undefined);

export function useLibraryMatchesError() {
  return useContext(LibraryMatchesErrorContext);
}

export function useLibraryMatches() {
  return useContext(LibraryMatchesContext);
}

/** Adds to each Collection the number of matching items it lists. */
export function withMatchCounts<T extends { id: string }>(
  collections: T[],
  counts: ReadonlyMap<string, number> | undefined
): (T & { matchCount?: number })[] {
  return counts
    ? collections.map((collection) => ({
        ...collection,
        matchCount: counts.get(collection.id) ?? 0,
      }))
    : collections;
}

export function useMatchCounted<T extends { id: string }>(
  collections: T[],
  kind: "feeds" | "sites" | "topics" | "tags"
) {
  const counts = useLibraryMatches()?.[kind];
  return useMemo(
    () => withMatchCounts(collections, counts),
    [collections, counts]
  );
}
