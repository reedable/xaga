import { createContext, useContext } from "react";

/** The Saved count of each pinned Tag, by tag ID. A Tag with no count yet is absent. */
export const PinnedTagCountsContext = createContext<{
  saved: ReadonlyMap<string, number>;
}>({ saved: new Map() });

export const usePinnedTagCounts = () => useContext(PinnedTagCountsContext);
