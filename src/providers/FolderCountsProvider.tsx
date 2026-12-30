import { useCallback, type ReactNode } from "react";
import { useIndexCounts } from "../hooks/useIndexCounts";
import type { Platform } from "../platform/Platform";
import { useFavorites } from "./FavoritesContext";
import { FolderCountsContext } from "./FolderCountsContext";
import { useHistoryNavigation } from "./HistoryNavigationContext";
import { useSmartFolders } from "./SmartFoldersContext";

/** Counts every folder in Favorites in one request while the Sidebar shows counts. */
export function FolderCountsProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const { tree } = useFavorites();
  const { folders: smartFolders } = useSmartFolders();
  const history = useHistoryNavigation();
  const historyEnabled = history?.enabled;
  const visitRevision = history?.visitRevision;
  const read = useCallback(
    async (platform: Platform, signal: AbortSignal) => {
      // A change of what a folder holds, or of what that lists, starts a new read.
      void [tree, smartFolders, historyEnabled, visitRevision];
      const counts = await platform.countFolders(
        signal,
        new Date().toISOString()
      );
      return new Map(counts.map(({ id, ...counts }) => [id, counts]));
    },
    [tree, smartFolders, historyEnabled, visitRevision]
  );
  const counts = useIndexCounts(
    read,
    enabled && tree.some(({ type }) => type === "group")
  );
  return (
    <FolderCountsContext.Provider value={counts}>
      {children}
    </FolderCountsContext.Provider>
  );
}
