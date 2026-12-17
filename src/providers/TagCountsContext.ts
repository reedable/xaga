import { createContext, useContext } from "react";
import type { Counts } from "../utils/collectionCounts";

/**
 * The counts of each Tag, by tag ID. A Tag without an unread or Saved item is absent.
 * Undefined until the counts are first read.
 */
export const TagCountsContext = createContext<
  ReadonlyMap<string, Counts> | undefined
>(undefined);

export const useTagCounts = () => useContext(TagCountsContext);
