import { createContext, useContext } from "react";
import type { Counts } from "../utils/collectionCounts";

/**
 * The counts of each folder in Favorites, by folder ID. Undefined until the counts are
 * first read, and without a folder that was added since.
 */
export const FolderCountsContext = createContext<
  ReadonlyMap<string, Counts> | undefined
>(undefined);

export const useFolderCounts = () => useContext(FolderCountsContext);
