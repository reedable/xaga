import { createContext } from "react";
import type { CollectionFilter, CountKind } from "../collectionFilter";

export type CollectionFilterContextValue = {
  filter: CollectionFilter;
  setFilter: (value: CollectionFilter) => void;
  /** Null under All, and while the index cannot supply counts. */
  countKind: CountKind | null;
};

export const CollectionFilterContext =
  createContext<CollectionFilterContextValue | null>(null);
