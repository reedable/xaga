import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { CollectionFilter, CountKind } from "../collectionFilter";
import { emptyLibraryFilter, isLibraryFilterSet } from "../libraryFilter";
import { useIndexStatus } from "./IndexStatusContext";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import { CollectionFilterContext } from "./CollectionFilterContext";

/**
 * Owns the Unread, Saved, or All choice and the library filter for this session.
 * The native View menu requests a change of the choice here and is told the
 * result, so it cannot differ.
 */
export function CollectionFilterProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [filter, setFilter] = useState<CollectionFilter>("all");

  useEffect(
    () => subscribe(() => platform.onCollectionFilterSelected(setFilter)),
    [platform]
  );
  useEffect(() => {
    void platform.setCollectionFilterMenu(filter).catch(pushError);
  }, [filter, platform, pushError]);

  // Counts and the library filter come from the index.
  const counted = useIndexStatus()?.state === "ready";
  const [libraryFilter, setLibraryFilter] = useState(emptyLibraryFilter);
  const libraryFiltering = counted && isLibraryFilterSet(libraryFilter);
  const countKind: CountKind | null = libraryFiltering
    ? "match"
    : counted && filter !== "all"
      ? filter
      : null;
  const countAll = counted && filter === "all" && !libraryFiltering;
  const value = useMemo(
    () => ({
      filter,
      setFilter,
      countKind,
      countAll,
      libraryFilter,
      setLibraryFilter,
      libraryFiltering,
    }),
    [filter, countKind, countAll, libraryFilter, libraryFiltering]
  );
  return (
    <CollectionFilterContext.Provider value={value}>
      {children}
    </CollectionFilterContext.Provider>
  );
}
