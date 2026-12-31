import { useRef } from "react";
import { IMPORTED } from "../../collections";
import type { CollectionFilter } from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useEntries from "../../hooks/useEntries";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { LibraryFilter, LibraryMatches } from "../../libraryFilter";
import { usePlatform, type Platform } from "../../platform/Platform";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useLibraryMatches } from "../../providers/LibraryMatchesContext";
import { historyPeriodOf } from "../../readingHistory";
import {
  isEntry,
  isFeed,
  isSite,
  isTag,
  isTopic,
  type Collection,
  type ListEntity,
} from "../../types";
import type { Counted } from "../../utils/collectionCounts";
import { entityMatchesTextFilter } from "../../utils/mergeAllEntitiesAnnotationChange";
import { listFeedEntries, matchesFilter } from "../list/newFeedList";

type ListOptions = {
  platform: Platform;
  signal: AbortSignal;
  filter: CollectionFilter;
  libraryFilter: LibraryFilter;
  /** Whether the index can match the library filter. If not, only its words apply. */
  libraryFiltering: boolean;
  /** The items the library filter matches, if they have been read. */
  matches: LibraryMatches | undefined;
  indexing: boolean;
};

async function listItems(
  collection: Collection,
  { platform, signal, filter, indexing }: ListOptions
): Promise<ListEntity[]> {
  if (collection.id === IMPORTED.id)
    return (await platform.listImportedEntries(signal, filter)).map(
      ({ entry }) => entry
    );
  if (collection.__kind === "smart-folder") {
    const { entities } = await platform.evaluateSmartFolder(
      signal,
      collection.id,
      true
    );
    return entities.filter((entity) => matchesFilter(entity, filter));
  }
  if (collection.__kind === "folder")
    return platform.listFolderEntities(
      signal,
      collection.id,
      filter,
      new Date().toISOString()
    );
  if (isTag(collection))
    return platform.listTagEntities(signal, [collection.id], filter);
  if (isFeed(collection))
    return listFeedEntries(
      collection.id,
      filter,
      indexing ? await platform.getLibrary() : undefined,
      (value) => platform.listEntries(signal, collection.url, value)
    );
  if (isTopic(collection))
    return platform.listTopicEntities(
      signal,
      collection.id,
      filter,
      "timestamp"
    );
  if (isSite(collection))
    return platform.listSiteEntries(signal, collection.id, filter);
  return platform.listAllEntities(signal, filter);
}

/** The items that opening a Collection lists under the current filters. */
async function listFilteredItems(
  collection: Collection,
  options: ListOptions
): Promise<ListEntity[]> {
  const { platform, signal, filter, libraryFilter, libraryFiltering } = options;
  const words = libraryFiltering ? "" : libraryFilter.text.trim();
  const period = historyPeriodOf(collection.id);
  if (period)
    return (
      await platform.listHistoryEntries(
        signal,
        period,
        new Date().toISOString(),
        filter,
        words,
        libraryFiltering ? libraryFilter : undefined
      )
    ).map(({ entry }) => entry);

  const items = await listItems(collection, options);
  if (!libraryFiltering)
    return items.filter((item) => entityMatchesTextFilter(item, words));
  const { ids } =
    options.matches ??
    (await platform.matchLibrary(
      signal,
      libraryFilter,
      filter,
      [],
      new Date().toISOString()
    ));
  return items.filter(({ id }) => ids.has(id));
}

/** Reads what opening a Collection would list, under the current library filter. */
export function useListFilteredItems() {
  const platform = usePlatform();
  const { libraryFilter, libraryFiltering } = useCollectionFilter();
  const matches = useLibraryMatches();
  const index = useIndexStatus();
  return (
    collection: Collection,
    filter: CollectionFilter,
    signal: AbortSignal
  ) =>
    listFilteredItems(collection, {
      platform,
      signal,
      filter,
      libraryFilter,
      libraryFiltering,
      matches,
      indexing: index?.state !== "off",
    });
}

/**
 * The menu item that marks as read what opening a Collection would list, as
 * Mark All Read does for the open list. It returns props rather than an element
 * because a Menu reads `disabled` from its direct children.
 */
export function useMarkCollectionRead(
  /** Absent for a row that is not a Collection. */
  collection: (Collection & Partial<Counted>) | undefined,
  closeMenu: () => void
) {
  const listFiltered = useListFilteredItems();
  const { pushError } = useErrorSink();
  const readOnly = useLibraryReadOnly();
  const { filter, libraryFiltering } = useCollectionFilter();
  const index = useIndexStatus();
  // Never aborted: marking can hide the row, and must finish without it.
  const abortController = useRef(new AbortController());
  const { markEntriesRead } = useEntries(abortController);

  async function markRead(target: Collection) {
    try {
      const items = await listFiltered(
        target,
        // An unread article is all that All could add to Unread.
        filter === "saved" ? "saved" : "unread",
        abortController.current.signal
      );
      // Saved and History can list articles that are read or in Trash.
      const ids = items
        .filter(isEntry)
        .filter((entry) => entry.isUnread && !entry.isTrashed)
        .map(({ id }) => id);
      if (ids.length) await markEntriesRead(ids);
    } catch (error) {
      pushError(error);
    }
  }

  // An index that is still being built can count too few.
  const counted = index?.state === "ready" && index.missing === "nothing";
  const nothingToMark =
    counted &&
    !!collection &&
    ((libraryFiltering && collection.matchCount === 0) ||
      (!collection.countPending &&
        (collection.unreadCount === 0 ||
          (filter === "saved" && collection.savedCount === 0))));

  return {
    "data-testid": "collection-mark-all-read",
    disabled: readOnly || nothingToMark,
    onClick: () => {
      closeMenu();
      if (collection) void markRead(collection);
    },
    children: "Mark All as Read",
  };
}
