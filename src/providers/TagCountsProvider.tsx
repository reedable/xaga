import type { ReactNode } from "react";
import { useIndexCounts } from "../hooks/useIndexCounts";
import type { Platform } from "../platform/Platform";
import { TagCountsContext } from "./TagCountsContext";

/** Counts every Tag in one request while the Sidebar shows counts. */
export function TagCountsProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const counts = useIndexCounts(readTagCounts, enabled);
  return (
    <TagCountsContext.Provider value={counts}>
      {children}
    </TagCountsContext.Provider>
  );
}

const readTagCounts = async (platform: Platform, signal: AbortSignal) =>
  new Map(
    (await platform.countTags(signal)).map(({ id, ...counts }) => [id, counts])
  );
