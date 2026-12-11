import { useCallback, useContext, useMemo } from "react";
import { usePins } from "../providers/PinsContext";
import { useSidebarSort } from "./useSidebarSort";
import { projectPinTree } from "../utils/projectPinTree";
import FeedsContext from "../providers/FeedsContext";
import TopicsContext from "../providers/TopicsContext";
import SitesContext from "../providers/SitesContext";
import { usePinnedEntries } from "./usePinnedEntries";
import { useMissingPins } from "./useMissingPins";
import { useSmartFolders } from "../providers/SmartFoldersContext";

/** The same resolved targets serve sidebar and native menu presentation. */
export function useShortcutTargets() {
  const entries = usePinnedEntries();
  const { tree } = usePins();
  const [sortMode] = useSidebarSort();
  const feeds = useContext(FeedsContext);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  if (!feeds || !topics || !sites)
    throw new Error("Shortcut targets require collection providers");
  const feedItems = feeds.feeds;
  const topicItems = topics.topics;
  const missing = useMissingPins(entries, feedItems, topicItems);
  const smartFolders = useSmartFolders();
  const targets = useMemo(
    () => [
      ...(sites.pinnedSites ?? []),
      ...smartFolders.folders.map((folder) => ({
        __kind: "smart-folder" as const,
        id: folder.id,
        title: folder.name,
        entryCount: 0,
        // An unavailable count contributes zero to sorting and totals.
        unreadCount: smartFolders.status.get(folder.id)?.unreadCount ?? 0,
        unavailable: !!smartFolders.status.get(folder.id)?.unavailable,
      })),
      // Article shortcuts show no counts and contribute zero to unread sorting.
      ...entries.map((entry) => ({ ...entry, entryCount: 0, unreadCount: 0 })),
      ...topics.pinnedTopicIds.flatMap((id) =>
        topicItems.filter((topic) => topic.id === id)
      ),
      ...feeds.pinnedFeedIds.flatMap((id) =>
        feedItems.filter((feed) => feed.id === id)
      ),
    ],
    [
      entries,
      feedItems,
      feeds.pinnedFeedIds,
      topicItems,
      topics.pinnedTopicIds,
      sites.pinnedSites,
      smartFolders.folders,
      smartFolders.status,
    ]
  );
  const pending = useCallback(
    (target: (typeof missing)[number]) =>
      target.type === "feed"
        ? feeds.hasLoaded === false
        : target.type === "topic"
          ? topics.hasLoaded === false
          : target.type === "smart-folder"
            ? !smartFolders.hasLoaded
            : target.type === "site" && sites.hasLoaded === false,
    [feeds.hasLoaded, topics.hasLoaded, sites.hasLoaded, smartFolders.hasLoaded]
  );
  const hierarchy = useMemo(
    () => projectPinTree(tree, targets, sortMode, pending),
    [tree, targets, sortMode, pending]
  );
  return { targets, missing, pending, hierarchy };
}
