import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import { historyCollection, historyPeriodFromId } from "../readingHistory";
import { useCallback, useContext, useMemo } from "react";
import { usePins } from "../providers/PinsContext";
import { useSidebarSort } from "./useSidebarSort";
import { projectPinTree } from "../utils/projectPinTree";
import FeedsContext from "../providers/FeedsContext";
import TopicsContext from "../providers/TopicsContext";
import SitesContext from "../providers/SitesContext";
import { usePinnedEntries } from "./usePinnedEntries";
import { useMissingPins } from "./useMissingPins";

/** The same resolved targets serve sidebar and native menu presentation. */
export function useShortcutTargets() {
  const entries = usePinnedEntries();
  const { tree, pins } = usePins();
  const historyEnabled = useHistoryNavigation()?.enabled ?? false;
  const [sortMode] = useSidebarSort();
  const feeds = useContext(FeedsContext);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  if (!feeds || !topics || !sites)
    throw new Error("Shortcut targets require collection providers");
  const feedItems = feeds.feeds;
  const topicItems = topics.topics;
  const missing = useMissingPins(entries, feedItems, topicItems);
  const targets = useMemo(
    () => [
      ...(sites.pinnedSites ?? []),
      ...(historyEnabled
        ? pins.flatMap((pin) => {
            const period =
              pin.type === "history" ? historyPeriodFromId(pin.id) : undefined;
            return period ? [historyCollection(period)] : [];
          })
        : []),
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
      pins,
      historyEnabled,
    ]
  );
  const pending = useCallback(
    (target: (typeof missing)[number]) =>
      target.type === "feed"
        ? feeds.hasLoaded === false
        : target.type === "topic"
          ? topics.hasLoaded === false
          : target.type === "site" && sites.hasLoaded === false,
    [feeds.hasLoaded, topics.hasLoaded, sites.hasLoaded]
  );
  const hierarchy = useMemo(
    () =>
      projectPinTree(
        tree,
        targets,
        sortMode,
        pending,
        (target) => target.type !== "history" || historyEnabled
      ),
    [tree, targets, sortMode, pending, historyEnabled]
  );
  return { targets, missing, pending, hierarchy };
}
