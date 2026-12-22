import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import {
  historyCollection,
  historyPeriodFromId,
  historyPeriodId,
} from "../readingHistory";
import { useCallback, useContext, useMemo } from "react";
import { usePins } from "../providers/PinsContext";
import { useCollectionFilter } from "./useCollectionFilter";
import { useHistoryCounts } from "../providers/HistoryCountsContext";
import { findCounts } from "../utils/collectionCounts";
import { projectPinTree } from "../utils/projectPinTree";
import FeedsContext from "../providers/FeedsContext";
import TopicsContext from "../providers/TopicsContext";
import SitesContext from "../providers/SitesContext";
import { usePinnedEntries } from "./usePinnedEntries";
import { useMissingPins } from "./useMissingPins";
import { useSmartFolders } from "../providers/SmartFoldersContext";
import { TagsContext } from "../providers/TagsContext";
import { findPinnedTag } from "../utils/tags";
import { useTagCounts } from "../providers/TagCountsContext";
import {
  useLibraryMatches,
  withMatchCounts,
} from "../providers/LibraryMatchesContext";

/** The same resolved targets serve sidebar and native menu presentation. */
export function useShortcutTargets() {
  const entries = usePinnedEntries();
  const { tree, pins } = usePins();
  const historyEnabled = useHistoryNavigation()?.enabled ?? false;
  const { countKind } = useCollectionFilter();
  const feeds = useContext(FeedsContext);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  if (!feeds || !topics || !sites)
    throw new Error("Shortcut targets require collection providers");
  const feedItems = feeds.feeds;
  const topicItems = topics.topics;
  const missing = useMissingPins(entries, feedItems, topicItems);
  const smartFolders = useSmartFolders();
  const tagState = useContext(TagsContext);
  const tagCounts = useTagCounts();
  const historyCounts = useHistoryCounts();
  const matches = useLibraryMatches();
  const targets = useMemo(
    () => [
      ...withMatchCounts(sites.pinnedSites ?? [], matches?.sites),
      ...smartFolders.folders.map((folder) => ({
        matchCount: matches && (matches.smartFolders.get(folder.id) ?? 0),
        __kind: "smart-folder" as const,
        id: folder.id,
        title: folder.name,
        entryCount: smartFolders.status.get(folder.id)?.entryCount ?? 0,
        // An unavailable folder has no items, so Unread and Saved hide it.
        unreadCount: smartFolders.status.get(folder.id)?.unreadCount ?? 0,
        savedCount: smartFolders.status.get(folder.id)?.savedCount ?? 0,
        countPending: !smartFolders.status.has(folder.id),
        unavailable: !!smartFolders.status.get(folder.id)?.unavailable,
      })),
      ...pins.flatMap((pin) => {
        const tag =
          pin.type === "tag"
            ? findPinnedTag(pin.id, tagState?.tags ?? [], tagState?.merging)
            : undefined;
        // The shortcut keeps its own identity while a merge resolves its name.
        return pin.type === "tag" && tag
          ? [
              {
                __kind: "tag" as const,
                id: pin.id,
                title: tag.title,
                entryCount: 0,
                ...findCounts(tagCounts, tag.id),
                matchCount: matches && (matches.tags.get(tag.id) ?? 0),
              },
            ]
          : [];
      }),
      ...(historyEnabled
        ? pins.flatMap((pin) => {
            const period =
              pin.type === "history" ? historyPeriodFromId(pin.id) : undefined;
            return period
              ? [
                  {
                    ...historyCollection(period, historyCounts),
                    matchCount:
                      matches &&
                      (matches.history.get(historyPeriodId(period)) ?? 0),
                  },
                ]
              : [];
          })
        : []),
      // Article shortcuts show no counts and contribute zero to sorting.
      ...entries.map((entry) => ({
        ...entry,
        entryCount: 0,
        unreadCount: 0,
        savedCount: 0,
      })),
      ...withMatchCounts(
        topics.pinnedTopicIds.flatMap((id) =>
          topicItems.filter((topic) => topic.id === id)
        ),
        matches?.topics
      ),
      ...withMatchCounts(
        feeds.pinnedFeedIds.flatMap((id) =>
          feedItems.filter((feed) => feed.id === id)
        ),
        matches?.feeds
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
      tagState?.tags,
      tagState?.merging,
      tagCounts,
      historyCounts,
      matches,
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
          : target.type === "smart-folder"
            ? !smartFolders.hasLoaded
            : target.type === "tag"
              ? tagState?.hasLoaded === false
              : target.type === "site" && sites.hasLoaded === false,
    [
      feeds.hasLoaded,
      topics.hasLoaded,
      sites.hasLoaded,
      smartFolders.hasLoaded,
      tagState?.hasLoaded,
    ]
  );
  const hierarchy = useMemo(
    () =>
      projectPinTree(
        tree,
        targets,
        countKind,
        pending,
        (target) => target.type !== "history" || historyEnabled
      ),
    [tree, targets, countKind, pending, historyEnabled]
  );
  return { targets, missing, pending, hierarchy };
}
