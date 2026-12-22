import { createContext } from "react";
import type { CollectionFilter, CountKind } from "../collectionFilter";
import type { LibraryFilter } from "../libraryFilter";

export type CollectionFilterContextValue = {
  filter: CollectionFilter;
  setFilter: (value: CollectionFilter) => void;
  /**
   * Null under All without a library filter, and while the index cannot supply
   * counts.
   */
  countKind: CountKind | null;
  /** Whether collections show their article counts: under All, with the index open. */
  countAll: boolean;
  libraryFilter: LibraryFilter;
  setLibraryFilter: (
    value: LibraryFilter | ((current: LibraryFilter) => LibraryFilter)
  ) => void;
  /** Whether the library filter is set and the index can match it. */
  libraryFiltering: boolean;
};

export const CollectionFilterContext =
  createContext<CollectionFilterContextValue | null>(null);
