import { createContext, useContext } from "react";
import type { Counts } from "../utils/collectionCounts";

/** The counts of each History period, by period ID. Undefined until first read. */
export const HistoryCountsContext = createContext<
  ReadonlyMap<string, Counts> | undefined
>(undefined);

export const useHistoryCounts = () => useContext(HistoryCountsContext);
