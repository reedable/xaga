import {
  historyCollection,
  historyPeriodOf,
  standardHistoryPeriods,
  type HistoryPeriod,
  type VisitedEntry,
} from "../../readingHistory";
import {
  useLibraryMatches,
  useMatchCounted,
  withMatchCounts,
} from "../../providers/LibraryMatchesContext";
import { useHistoryNavigation } from "../../providers/HistoryNavigationContext";
import { onArticleMoved, onTrashEmptied } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import { onImportedCleared } from "../../events/imported";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import {
  isIndexStatusError,
  useIndexReadErrors,
} from "../../hooks/useIndexReadErrors";
import TopicsContext from "../../providers/TopicsContext";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { errorCode } from "../../platform/errors";
import type { CollectionFilter } from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useTagCounts } from "../../providers/TagCountsContext";
import { findCounts } from "../../utils/collectionCounts";
import { useResolvedFavorites } from "../../hooks/useResolvedFavorites";
import { useFavorites } from "../../providers/FavoritesContext";
import { favoriteFolders, favoriteTargets } from "../../favorites";
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import useAbortController from "../../hooks/useAbortController";
import useEntries from "../../hooks/useEntries";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import { useFeeds } from "../../hooks/useFeeds";
import { useMissingFavorites } from "../../hooks/useMissingFavorites";
import { useFavoriteEntries } from "../../hooks/useFavoriteEntries";
import useRouter from "../../hooks/useRouter";
import { useSites } from "../../hooks/useSites";
import { useTopics } from "../../hooks/useTopics";
import { usePlatform } from "../../platform/Platform";
import { useTags } from "../../providers/TagsContext";
import {
  ALL_ENTITIES,
  IMPORTED,
  TRASH,
  favoriteArticleId,
} from "../../collections";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import {
  isEntry,
  isFeed,
  isPartialAnnotation,
  isSite,
  isTag,
  isTopic,
  type Collection,
  type Entry,
  type Filter,
  type ListEntity,
  type ManagedEntity,
  type NewFeedList,
  type TopicSort,
} from "../../types";
import { articleScopeEntities } from "../../utils/articleScopeEntities";
import {
  entityMatchesTextFilter,
  mergeAllEntitiesAnnotationChange,
} from "../../utils/mergeAllEntitiesAnnotationChange";
import { listFeedEntries, matchesFilter } from "./newFeedList";
import { keepListedRows } from "./keepListedRows";
import { getEntityDate } from "../../utils/formatDate";
import { useHeldPlaces } from "../../hooks/useHeldPlaces";
import type { StartupView } from "./useRestoreStartupView";
import { sortCollections } from "../../utils/collectionCounts";

type DataOptions = {
  startupView?: StartupView;
  newFeed?: NewFeedList;
  state: ReturnType<typeof useRouter>["state"];
  filter: CollectionFilter;
  readOnly: boolean;
  replaceAnnotationSelection: ReturnType<
    typeof useRouter
  >["replaceAnnotationSelection"];
};

const noEntities: ManagedEntity[] = [];

/** How long a row shows that it was marked as read before it leaves. */
const MARKED_ROW_DELAY = 800;
/** Matches the `Leaving` transition in EntityList.module.css. */
export const LEAVING_DURATION = 250;
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const entityTime = (row: ManagedEntity) => getEntityDate(row)?.getTime() ?? NaN;

export function useEntityListData({
  startupView,
  newFeed,
  state,
  filter,
  readOnly,
  replaceAnnotationSelection,
}: DataOptions) {
  const index = useIndexStatus()?.state;
  const indexing = index !== "off";
  const initializing = index === "preparing";
  const [initializingAtMount] = useState(initializing);
  const [liveRequestSettled, setLiveRequestSettled] = useState(false);
  const deferStartupList =
    initializingAtMount && !liveRequestSettled && initializing;
  const indexReady = index === "ready";
  const {
    collection: openCollection,
    isMissing: scopeMissing,
    favoriteId,
  } = useOpenCollection();
  const { collectionId = ALL_ENTITIES.id } = state;
  // Back, Forward and opening an article restore the route as a new object; keep
  // the period while its ID is unchanged so the open list is not read again.
  const historyPeriod = useMemo(
    () => historyPeriodOf(collectionId),
    [collectionId]
  );
  const savedHistory = useHistoryNavigation();
  const historyOptions = useMemo(
    () =>
      savedHistory?.enabled
        ? [
            ...standardHistoryPeriods,
            ...(savedHistory.years ?? []).map((year): HistoryPeriod => ({
              type: "year",
              year,
            })),
          ].map((period) => historyCollection(period))
        : [],
    [savedHistory?.enabled, savedHistory?.years]
  );
  const listLoading = useRef(false);
  const tagSelectionKey = JSON.stringify(
    state.tagIds ?? (isTag(openCollection) ? [openCollection.id] : undefined)
  );
  /** The open Tag, or the Tags that are browsed together. */
  const tagIds: string[] | undefined = useMemo(
    () =>
      tagSelectionKey === undefined ? undefined : JSON.parse(tagSelectionKey),
    [tagSelectionKey]
  );
  const {
    tags,
    hasLoaded: tagsLoaded,
    renaming = [],
    deleting = [],
    merging = [],
  } = useTags();
  const tagOptions = useMemo(
    () => [
      ...tags,
      ...(tagIds ?? [])
        .filter((id) => !tags.some((tag) => tag.id === id))
        .map((id) => ({
          id,
          title: "Unavailable Tag",
          __kind: "tag" as const,
        })),
    ],
    [tags, tagIds]
  );
  const { countKind, libraryFilter, libraryFiltering } = useCollectionFilter();
  const libraryMatches = useLibraryMatches();
  const tagCounts = useTagCounts();
  const countedTags = useHeldPlaces(
    "tags",
    useMemo(
      () =>
        withMatchCounts(tagOptions, libraryMatches?.tags).map((tag) => ({
          ...tag,
          ...findCounts(tagCounts, tag.id),
          title: tag.title,
        })),
      [tagOptions, tagCounts, libraryMatches]
    ),
    tagsLoaded
  );
  const sortedTagOptions = useMemo(
    () => sortCollections(countedTags, countKind),
    [countedTags, countKind]
  );
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const reportIndexError = useIndexReadErrors();
  const favoriteEntries = useFavoriteEntries();
  const { hierarchy: favoriteHierarchy, targets: resolvedFavorites } =
    useResolvedFavorites();
  /** The favorite article whose own items are listed. */
  const listedArticleId = favoriteArticleId(state);
  const [scopedArticle, setScopedArticle] = useState<Entry | null>(null);
  const articleRequestRef = useRef(0);
  const listRequestRef = useRef(0);
  const articleStateRef = useRef<{ version: number; entry?: Entry }>({
    version: 0,
  });
  const listedArticleRef = useRef(listedArticleId);
  listedArticleRef.current = listedArticleId;
  const smartFolders = useSmartFolders();
  const smartFolder =
    openCollection?.__kind === "smart-folder"
      ? smartFolders.folders.find(({ id }) => id === openCollection.id)
      : undefined;
  const smartFolderId = smartFolder?.id;
  const criteriaKey = JSON.stringify(smartFolder?.criteria);
  const favoriteFolderId =
    openCollection?.__kind === "folder" ? openCollection.id : undefined;
  const { tree } = useFavorites();
  /** What the open folder holds, with the criteria of its Smart Folders. */
  const folderContents = useMemo(
    () =>
      favoriteTargets(
        favoriteFolders(tree).filter(({ id }) => id === favoriteFolderId)
      ).map((target) => ({
        target,
        criteria:
          target.type === "smart-folder"
            ? smartFolders.folders.find(({ id }) => id === target.id)?.criteria
            : undefined,
      })),
    [tree, favoriteFolderId, smartFolders.folders]
  );
  const folderContentsKey = JSON.stringify(folderContents);
  const statusUnavailable = !!(
    smartFolderId && smartFolders.status.get(smartFolderId)?.unavailable
  );
  const [unavailableFolder, setUnavailableFolder] = useState<string>();
  const topicsLoaded = useContext(TopicsContext)?.hasLoaded !== false;
  const folderUnavailable =
    statusUnavailable ||
    (!!smartFolderId && unavailableFolder === smartFolderId);
  const [abort, abortControllerRef] = useAbortController();
  const {
    topics,
    hasLoaded: topicOptionsLoaded,
    listTopicEntities,
  } = useTopics(abortControllerRef);
  const {
    sites,
    hasLoaded: sitesLoaded,
    listSiteEntries,
  } = useSites(abortControllerRef);

  const {
    feeds,
    hasLoaded: feedsLoaded,
    loading: loadingFeeds,
    refreshing: refreshSpin,
    refreshAllFeeds,
  } = useFeeds(abortControllerRef);

  const countedTopics = useHeldPlaces(
    "topics",
    useMatchCounted(topics, "topics"),
    topicOptionsLoaded
  );
  const countedFeeds = useHeldPlaces(
    "feeds",
    useMatchCounted(feeds, "feeds"),
    feedsLoaded
  );
  const countedSites = useHeldPlaces(
    "sites",
    useMatchCounted(sites, "sites"),
    sitesLoaded
  );
  const sortedTopics = useMemo(
    () => sortCollections(countedTopics, countKind),
    [countedTopics, countKind]
  );
  const sortedFeeds = useMemo(
    () => sortCollections(countedFeeds, countKind),
    [countedFeeds, countKind]
  );
  const missingFavorites = useMissingFavorites(favoriteEntries, feeds, topics);
  const [loading, setLoading] = useState(false);

  const selectedScope = useMemo((): Collection | Entry => {
    if (state.tagIds)
      return {
        id: "__TAGS__",
        title: state.tagIds.length
          ? state.tagIds
              .map(
                (id) =>
                  tagOptions.find((tag) => tag.id === id)?.title ??
                  "Unavailable Tag"
              )
              .join(" + ")
          : "All Items", // TODO Make annotations taggable
      };
    const found = listedArticleId
      ? scopedArticle?.id === listedArticleId
        ? scopedArticle
        : favoriteEntries.find((entry) => entry.id === listedArticleId)
      : openCollection;
    return found ?? { id: listedArticleId ?? collectionId, title: "Loading…" };
  }, [
    state.tagIds,
    tagOptions,
    listedArticleId,
    scopedArticle,
    favoriteEntries,
    openCollection,
    collectionId,
  ]);
  // Nothing says how to list a Collection until its list has loaded.
  const scopeReady = !!(state.tagIds || listedArticleId || openCollection);

  const siteOptions = useMemo(
    () => sortCollections(countedSites, countKind),
    [countedSites, countKind]
  );
  const { listEntries, listAllEntities, markEntriesRead, markEntryUnread } =
    useEntries(abortControllerRef);

  const {
    onFeedsRefreshed,
    onUnreadChanged,
    onBookmarkChanged,
    onAnnotationChanged,
    onAnnotationReplaced,
    onAnnotationDeleted,
    onEmbeddingsChanged,
  } = useEvents();

  const [snapshotResult, setSnapshotResult] = useState<{
    key: string;
    platform: typeof platform;
    entities?: ManagedEntity[];
  }>();
  const [acceptedEntities, setEntities] = useState<ManagedEntity[]>([]);
  /** The list that `acceptedEntities` belongs to. */
  const [acceptedList, setAcceptedList] = useState<string>();
  /** The list whose last read failed. */
  const [failedList, setFailedList] = useState<string>();
  // Kept apart from the entities, which change events replace.
  const [visits, setVisits] = useState<ReadonlyMap<string, VisitedEntry>>(
    new Map()
  );
  const [importDates, setImportDates] = useState<ReadonlyMap<string, string>>(
    new Map()
  );
  const visitsRef = useRef(visits);
  visitsRef.current = visits;
  const importDatesRef = useRef(importDates);
  importDatesRef.current = importDates;
  /** When the import that lists an article in Imported was made. */
  const findImportedAt = useCallback(
    (entryId: string) => importDates.get(entryId),
    [importDates]
  );
  const findSavedVisitView = savedHistory?.findVisitView;
  /** When the visit that lists an article in this History Collection was made. */
  const findVisitedAt = useCallback(
    (entryId: string) => visits.get(entryId)?.visitedAt,
    [visits]
  );
  /** The view recorded for the visit that lists an article in this History Collection. */
  const findVisitView = useCallback(
    (entryId: string) => {
      const visit = visits.get(entryId);
      return (
        visit &&
        (findSavedVisitView?.(entryId, visit.visitedAt) ??
          visit.articleView ??
          undefined)
      );
    },
    [visits, findSavedVisitView]
  );
  // Without the index, words filter the listed rows and Tags are unavailable.
  const libraryText = libraryFiltering ? "" : libraryFilter.text.trim();
  const historyLibraryKey =
    historyPeriod && JSON.stringify([libraryFiltering, libraryFilter]);
  const [chosenTopicSort, setTopicSort] = useState<TopicSort>(
    indexReady ? "similarity" : "timestamp"
  );
  if (!indexReady && chosenTopicSort === "similarity")
    setTopicSort("timestamp");
  const topicSort = indexReady ? chosenTopicSort : "timestamp";
  const [appliedStartupView, setAppliedStartupView] = useState<StartupView>();
  if (startupView && startupView !== appliedStartupView) {
    setAppliedStartupView(startupView);
  }
  // Tie accepted rows to the inputs that established their membership.
  const resultKey = JSON.stringify([
    indexing,
    deferStartupList,
    collectionId,
    listedArticleId,
    filter,
    tagSelectionKey,
    state.tagSelectionRevision,
    criteriaKey,
    statusUnavailable,
    topicSort,
    historyLibraryKey,
  ]);
  // History, Trash, and an article's items are read from the library files.
  const indexBacked =
    !historyPeriod && !listedArticleId && collectionId !== TRASH.id;
  // Vectors decide which items belong to a Topic.
  const problem = useIndexProblem(
    isTopic(selectedScope) ||
      smartFolder?.criteria.topicIds.length ||
      folderContents.some(
        ({ target, criteria }) =>
          target.type === "topic" || criteria?.topicIds.length
      )
      ? "vectors"
      : "rows"
  );
  const indexProblem = indexBacked ? problem : undefined;
  const indexBlocked = !!indexProblem && indexProblem !== "incomplete";
  // Which list is open, whatever the index can currently do for it.
  const listKey = JSON.stringify([
    collectionId,
    listedArticleId,
    filter,
    tagSelectionKey,
    criteriaKey,
    historyLibraryKey,
  ]);
  const readFailed = !indexBlocked && failedList === listKey;
  // While a read runs, the previous list stays. Without one, it would pass for this list.
  const entities =
    (indexBlocked || readFailed) && acceptedList !== listKey
      ? noEntities
      : acceptedEntities;
  /** What established the listed rows, and what a read would establish now. */
  const establishedKey = useRef<string>(undefined);
  const membershipKeyRef = useRef<string>(undefined);
  const accept = useCallback(
    (
      values: ManagedEntity[],
      /** Set to keep the rows that another read of the same list no longer has. */
      timeOf?: (row: ManagedEntity) => number
    ) => {
      const readAgain = establishedKey.current === membershipKeyRef.current;
      establishedKey.current = membershipKeyRef.current;
      setEntities((current) =>
        timeOf && readAgain ? keepListedRows(current, values, timeOf) : values
      );
      setAcceptedList(listKey);
      setFailedList(undefined);
    },
    [listKey]
  );
  const allEntitiesMergeRef = useRef({ id: selectedScope.id, filter });
  allEntitiesMergeRef.current = { id: selectedScope.id, filter };

  // The library filter applies to Collections, not Trash or an article's items.
  const libraryScoped = !listedArticleId && collectionId !== TRASH.id;
  // History rows arrive already matched, so they need no second pass.
  const libraryPending =
    libraryScoped &&
    !historyPeriod &&
    libraryFiltering &&
    libraryMatches === undefined;
  // A list keeps the items it has accepted: managing one must not remove it.
  // Another list, another filter, or Refresh starts again.
  const [refreshRevision, setRefreshRevision] = useState(0);
  const membershipKey = JSON.stringify([
    resultKey,
    libraryFilter,
    refreshRevision,
  ]);
  membershipKeyRef.current = membershipKey;
  const [accepted, setAccepted] = useState<{
    key: string;
    matches: typeof libraryMatches;
    ids: ReadonlySet<string>;
  }>();
  // Leaving a list forgets it, even before the next one's matches arrive.
  if (accepted && accepted.key !== membershipKey && !libraryMatches)
    setAccepted(undefined);
  if (
    libraryMatches &&
    (accepted?.key !== membershipKey || accepted.matches !== libraryMatches)
  )
    setAccepted({
      key: membershipKey,
      matches: libraryMatches,
      ids:
        accepted?.key === membershipKey
          ? new Set([...accepted.ids, ...libraryMatches.ids])
          : libraryMatches.ids,
    });
  const acceptedIds =
    accepted?.key === membershipKey ? accepted.ids : libraryMatches?.ids;
  const filterByLibrary = useCallback(
    <T extends ManagedEntity>(values: T[]) => {
      if (!libraryScoped) return values;
      if (libraryFiltering)
        return historyPeriod
          ? values
          : values.filter(({ id }) => acceptedIds?.has(id));
      return libraryText
        ? values.filter((value) => entityMatchesTextFilter(value, libraryText))
        : values;
    },
    [libraryScoped, libraryFiltering, acceptedIds, libraryText, historyPeriod]
  );
  const displayEntities = useMemo(
    () => filterByLibrary(entities),
    [entities, filterByLibrary]
  );
  const displayEntitiesRef = useRef(displayEntities);
  displayEntitiesRef.current = displayEntities;

  const requestArticleScope = useCallback(async () => {
    if (!listedArticleId || deferStartupList) return;
    const version = ++articleRequestRef.current;
    const stateVersion = articleStateRef.current.version;
    const signal = abortControllerRef.current.signal;
    setLoading(true);
    listLoading.current = true;
    try {
      const article = await platform.readArticleScope(signal, listedArticleId);
      const next = await articleScopeEntities(article, (id, refs) =>
        platform.readEntryImages(signal, id, refs)
      );
      if (
        signal.aborted ||
        version !== articleRequestRef.current ||
        listedArticleRef.current !== listedArticleId
      )
        return;
      // State events can arrive while rendering/ordering a file-read snapshot.
      const latest = articleStateRef.current;
      if (latest.version > stateVersion && latest.entry?.id === article.id) {
        article.isUnread = latest.entry.isUnread;
        article.color = latest.entry.color;
        article.isSaved = latest.entry.isSaved;
      }
      setScopedArticle(article);
      setVisits(new Map());
      accept(next);
      setSnapshotResult({
        key: resultKey,
        platform,
        entities: startupView ? next : undefined,
      });
    } catch (error) {
      if (!signal.aborted && listedArticleRef.current === listedArticleId) {
        setFailedList(listKey);
        pushError(error);
      }
    } finally {
      if (
        !signal.aborted &&
        version === articleRequestRef.current &&
        listedArticleRef.current === listedArticleId
      ) {
        listLoading.current = false;
        setLoading(false);
        setLiveRequestSettled(true);
      }
    }
  }, [
    listedArticleId,
    abortControllerRef,
    platform,
    pushError,
    resultKey,
    listKey,
    accept,
    deferStartupList,
    startupView,
  ]);

  // The articles Add Feed returned for the feed just added, with the filter that
  // was current when they arrived. The list shows them until the user leaves the
  // feed, changes the filter, or refreshes, and then reads the index as usual.
  const newFeedRef = useRef<{ list: NewFeedList; filter: Filter }>(undefined);
  const seenNewFeed = useRef<NewFeedList>(undefined);
  useEffect(() => {
    if (newFeed === seenNewFeed.current) return;
    seenNewFeed.current = newFeed;
    newFeedRef.current = newFeed && { list: newFeed, filter };
  });

  const requestEntities = useCallback(
    async (selectedList: Collection | Entry, conflict = false) => {
      const shown = newFeedRef.current;
      if (
        shown &&
        !(isFeed(selectedList) && selectedList.id === shown.list.feedId)
      )
        newFeedRef.current = undefined;
      if (deferStartupList) return;
      if (!scopeReady) return;
      if (indexing && listedArticleId) {
        await requestArticleScope();
        return;
      }
      const signal = abortControllerRef.current.signal;
      const request = ++listRequestRef.current;
      // The articles that Add Feed returned need no index. The rest waits for it.
      if (
        indexBlocked &&
        !(newFeedRef.current?.filter === filter && filter !== "saved")
      ) {
        listLoading.current = false;
        setLoading(false);
        return;
      }
      const commit = (
        entries: ListEntity[],
        timeOf?: (row: ManagedEntity) => number
      ) => {
        if (signal.aborted || request !== listRequestRef.current) return;
        setVisits(new Map());
        accept(entries, timeOf);
        setSnapshotResult({
          key: resultKey,
          platform,
          entities: startupView ? entries : undefined,
        });
      };
      setLoading(true);
      listLoading.current = true;

      try {
        if (historyPeriod) {
          const visited = await platform.listHistoryEntries(
            signal,
            historyPeriod,
            new Date().toISOString(),
            filter,
            libraryText && historyPeriod ? libraryText : "",
            libraryFiltering ? libraryFilter : undefined
          );
          if (!signal.aborted && request === listRequestRef.current) {
            const historyEntries = visited.map(({ entry }) => entry);
            const times = new Map([
              ...visitsRef.current,
              ...visited.map((value) => [value.entry.id, value] as const),
            ]);
            setVisits(times);
            accept(historyEntries, ({ id }) =>
              Date.parse(times.get(id)?.visitedAt ?? "")
            );
            setSnapshotResult({
              key: resultKey,
              platform,
              entities: startupView ? historyEntries : undefined,
            });
          }
        } else if (selectedList.id === IMPORTED.id) {
          const imported = await platform.listImportedEntries(signal, filter);
          const dates = new Map([
            ...importDatesRef.current,
            ...imported.map(
              ({ entry, importedAt }) => [entry.id, importedAt] as const
            ),
          ]);
          if (!signal.aborted && request === listRequestRef.current)
            setImportDates(dates);
          commit(
            imported.map(({ entry }) => entry),
            ({ id }) => Date.parse(dates.get(id) ?? "")
          );
        } else if (selectedList.id === TRASH.id) {
          commit(await platform.listTrashedEntries(signal));
        } else if (indexing && smartFolderId) {
          setUnavailableFolder(undefined);
          try {
            const { entities } = await platform.evaluateSmartFolder(
              signal,
              smartFolderId,
              true
            );
            commit(
              entities.filter((entity) => matchesFilter(entity, filter)),
              entityTime
            );
          } catch (error) {
            if (errorCode(error) !== "smart-folder:missing-criteria")
              throw error;
            if (!signal.aborted && request === listRequestRef.current) {
              setUnavailableFolder(smartFolderId);
              accept([]);
              setSnapshotResult(undefined);
            }
          }
        } else if (indexing && favoriteFolderId) {
          commit(
            await platform.listFolderEntities(
              signal,
              favoriteFolderId,
              filter,
              new Date().toISOString()
            ),
            entityTime
          );
        } else if (indexing && tagIds !== undefined) {
          const entries = await platform.listTagEntities(
            signal,
            tagIds,
            filter
          );
          commit(entries, entityTime);
        } else if (isFeed(selectedList)) {
          const returned = newFeedRef.current;
          if (
            returned?.list.feedId === selectedList.id &&
            returned.filter === filter &&
            filter !== "saved"
          ) {
            commit(returned.list.entries, entityTime);
          } else {
            newFeedRef.current = undefined;
            commit(
              await listFeedEntries(
                selectedList.id,
                filter,
                indexing ? await platform.getLibrary() : undefined,
                (value) => listEntries(selectedList, value)
              ),
              entityTime
            );
          }
        } else if (indexing && isTopic(selectedList)) {
          const entities = conflict
            ? await platform.listTopicEntities(
                signal,
                selectedList.id,
                filter,
                topicSort
              )
            : await listTopicEntities(selectedList.id, filter, topicSort);
          // An edited Topic establishes a new list.
          if (entities)
            commit(
              entities,
              conflict
                ? undefined
                : topicSort === "similarity"
                  ? () => NaN
                  : entityTime
            );
        } else if (indexing && isSite(selectedList)) {
          const entries = await listSiteEntries(selectedList.id, filter);
          if (entries) commit(entries, entityTime);
        } else {
          const entries = await listAllEntities(filter);
          if (entries) commit(entries, entityTime);
        }
      } catch (error) {
        if (!signal.aborted && request === listRequestRef.current) {
          // The index status explains a refused read, and reads the list again.
          if (isIndexStatusError(error)) return;
          setFailedList(listKey);
          if (conflict)
            pushError({
              code: "app:error",
              message: "Couldn’t reload the open topic.",
              detail: String(error),
            });
          else if (indexing && indexBacked) reportIndexError(error);
          else pushError(error);
        }
      } finally {
        if (!signal.aborted && request === listRequestRef.current) {
          listLoading.current = false;
          setLoading(false);
          setLiveRequestSettled(true);
        }
      }
    },
    [
      indexing,
      deferStartupList,
      startupView,
      scopeReady,
      smartFolderId,
      favoriteFolderId,
      tagIds,
      platform,
      abortControllerRef,
      pushError,
      listedArticleId,
      requestArticleScope,
      filter,
      historyPeriod,
      libraryText,
      libraryFilter,
      libraryFiltering,
      listEntries,
      listTopicEntities,
      listSiteEntries,
      listAllEntities,
      topicSort,
      resultKey,
      listKey,
      accept,
      indexBacked,
      indexBlocked,
      reportIndexError,
    ]
  );

  useEffect(() => {
    if (!historyPeriod) return;
    const subscription = platform.onReadingHistoryCleared(() => {
      void requestEntities(selectedScope);
    });
    return () => {
      void subscription.then((dispose) => dispose()).catch(pushError);
    };
  }, [historyPeriod, platform, pushError, requestEntities, selectedScope]);

  useEffect(() => {
    if (selectedScope.id !== IMPORTED.id) return;
    const subscription = platform.onBookmarksImported(() => {
      void requestEntities(selectedScope);
    });
    return () => {
      void subscription.then((dispose) => dispose()).catch(pushError);
    };
  }, [platform, pushError, requestEntities, selectedScope]);

  const handleRefresh = useCallback(async () => {
    setRefreshRevision((revision) => revision + 1);
    newFeedRef.current = undefined;
    if (
      historyPeriod ||
      selectedScope.id === TRASH.id ||
      tagIds !== undefined ||
      ((smartFolderId || favoriteFolderId) && readOnly)
    ) {
      void requestEntities(selectedScope);
      return;
    }
    if (readOnly || refreshSpin || loadingFeeds) return;
    await refreshAllFeeds();
  }, [
    historyPeriod,
    tagIds,
    smartFolderId,
    favoriteFolderId,
    requestEntities,
    selectedScope,
    refreshAllFeeds,
    refreshSpin,
    loadingFeeds,
    readOnly,
  ]);

  const handleMarkEntriesRead = useCallback(async () => {
    if (readOnly || selectedScope.id === TRASH.id) return;
    // History lists articles in Trash, which cannot change.
    const ids = displayEntities
      .filter(isEntry)
      .filter((entry) => !entry.isTrashed)
      .map((entry) => entry.id);
    if (ids.length) await markEntriesRead(ids);
  }, [displayEntities, markEntriesRead, readOnly, selectedScope.id]);

  /** The row that takes the place of removed ones. None when no row is left. */
  const [rowAfterRemoval, setRowAfterRemoval] = useState<{ id?: string }>();
  /** The rows that are closing before they are removed. */
  const [leavingIds, setLeavingIds] = useState<ReadonlySet<string>>(new Set());
  /**
   * Marks articles read from the menu of the row `from`. The user is done with
   * them, so Unread stops listing them, once the user has seen them change.
   * An article's own items ignore the filter.
   */
  const markListedEntriesRead = useCallback(
    async (ids: Entry["id"][], from: Entry["id"]) => {
      const list = membershipKeyRef.current;
      const saved = await markEntriesRead(ids);
      if (filter !== "unread" || listedArticleId || !saved.length) return;
      await wait(MARKED_ROW_DELAY);
      if (list !== membershipKeyRef.current) return;
      // One that was marked as unread again stays.
      const marked = new Set(
        displayEntitiesRef.current
          .filter(isEntry)
          .filter(({ id, isUnread }) => !isUnread && saved.includes(id))
          .map(({ id }) => id)
      );
      if (!marked.size) return;
      setLeavingIds((current) => new Set([...current, ...marked]));
      await wait(LEAVING_DURATION);
      setLeavingIds(
        (current) => new Set([...current].filter((id) => !marked.has(id)))
      );
      if (list !== membershipKeyRef.current) return;
      const rows = displayEntitiesRef.current;
      const index = rows.findIndex(({ id }) => id === from);
      const stays = ({ id }: ManagedEntity) => !marked.has(id);
      setRowAfterRemoval({
        id: (rows.slice(index).find(stays) ?? rows.findLast(stays))?.id,
      });
      setEntities((current) => current.filter(stays));
    },
    [markEntriesRead, filter, listedArticleId]
  );

  const selectedScopeRef = useRef(selectedScope);
  selectedScopeRef.current = selectedScope;

  const selectionRevision = useRef(state.tagSelectionRevision);
  useEffect(() => {
    abort();
    if (selectionRevision.current !== state.tagSelectionRevision) {
      const replaced = state.tagSelectionRevision !== undefined;
      selectionRevision.current = state.tagSelectionRevision;
      if (replaced) {
        ++listRequestRef.current;
        listLoading.current = false;
        setLoading(false);
        return;
      }
    }
    (async () => {
      requestEntities(selectedScopeRef.current);
    })();
    // Depend on IDs, not objects, so feed/topic identity changes from
    // requestFeeds/requestTopics don't re-trigger a full list reload.
  }, [
    scopeReady,
    tagSelectionKey,
    state.tagSelectionRevision,
    listedArticleId,
    collectionId,
    criteriaKey,
    // A favorite added to the open folder adds its items.
    folderContentsKey,
    statusUnavailable,
    requestEntities,
    abort,
  ]);

  // A list read during a build lacks items that the build has since added.
  const incomplete = indexProblem === "incomplete";
  const wasIncomplete = useRef({ listKey, incomplete });
  useEffect(() => {
    const previous = wasIncomplete.current;
    wasIncomplete.current = { listKey, incomplete };
    if (previous.incomplete && !incomplete && previous.listKey === listKey)
      void requestEntities(selectedScopeRef.current);
  }, [incomplete, listKey, requestEntities]);

  useEffect(
    () =>
      onDocumentConflict(({ kind, id }) => {
        if (kind === "entry" && id === listedArticleId) {
          void requestArticleScope();
        } else if (kind === "topic") {
          const scope = selectedScopeRef.current;
          if (isTopic(scope) && scope.id === id)
            void requestEntities(scope, true);
        }
      }),
    [listedArticleId, requestArticleScope, requestEntities]
  );

  useEffect(() => {
    return onEmbeddingsChanged(() => {
      const scope = selectedScopeRef.current;
      if (isSite(scope)) void requestEntities(scope);
    });
  }, [onEmbeddingsChanged, requestEntities]);

  useEffect(() => {
    return onUnreadChanged((entries) => {
      const changes = new Map(entries.map((entry) => [entry.id, entry]));
      const scopedEntry = changes.get(listedArticleRef.current ?? "");
      if (scopedEntry) {
        articleStateRef.current = {
          version: articleStateRef.current.version + 1,
          entry: scopedEntry,
        };
      }
      setEntities((prev) =>
        prev.map((entry) => changes.get(entry.id) ?? entry)
      );
    });
  }, [onUnreadChanged]);

  useEffect(() => {
    return onBookmarkChanged((entry) => {
      if (entry.id === listedArticleRef.current) {
        articleStateRef.current = {
          version: articleStateRef.current.version + 1,
          entry,
        };
      }
      setEntities((prev) => prev.map((p) => (p.id === entry.id ? entry : p)));
    });
  }, [onBookmarkChanged]);

  useEffect(() => {
    return onAnnotationChanged((entity) => {
      if (
        listedArticleId &&
        isPartialAnnotation(entity) &&
        entity.reference === listedArticleId
      ) {
        void requestArticleScope();
        return;
      }
      const active = allEntitiesMergeRef.current;
      setEntities((current) =>
        mergeAllEntitiesAnnotationChange(
          current,
          entity,
          active.id === ALL_ENTITIES.id,
          active.filter
        )
      );
    });
  }, [onAnnotationChanged, listedArticleId, requestArticleScope]);

  useEffect(() => {
    return onAnnotationReplaced(({ oldId, entity }) => {
      if (isPartialAnnotation(entity))
        replaceAnnotationSelection(oldId, entity);
      if (
        listedArticleId &&
        isPartialAnnotation(entity) &&
        entity.reference === listedArticleId
      ) {
        void requestArticleScope();
        return;
      }
      setEntities((prev) =>
        prev.map((value) => (value.id === oldId ? entity : value))
      );
      // The replacement keeps its predecessor's place in the list.
      setAccepted((current) =>
        current?.ids.has(oldId)
          ? { ...current, ids: new Set([...current.ids, entity.id]) }
          : current
      );
    });
  }, [
    onAnnotationReplaced,
    listedArticleId,
    requestArticleScope,
    replaceAnnotationSelection,
  ]);

  useEffect(() => {
    return onAnnotationDeleted((id) => {
      replaceAnnotationSelection(id);
      if (listedArticleId) {
        void requestArticleScope();
        return;
      }
      setEntities((prev) => prev.filter((p) => p.id !== id));
    });
  }, [
    onAnnotationDeleted,
    listedArticleId,
    requestArticleScope,
    replaceAnnotationSelection,
  ]);

  useEffect(() => {
    return onFeedsRefreshed(() => {
      newFeedRef.current = undefined;
      if (tagIds === undefined)
        return requestEntities(selectedScopeRef.current);
    });
  }, [onFeedsRefreshed, requestEntities, tagIds]);

  useEffect(
    () =>
      onArticleMoved(({ id, isTrashed }) =>
        setEntities((current) =>
          current.map((entity) =>
            entity.id === id && isEntry(entity)
              ? { ...entity, isTrashed }
              : entity
          )
        )
      ),
    []
  );

  useEffect(
    () =>
      onTrashEmptied((ids) => {
        const removed = new Set(ids);
        setEntities((current) =>
          current.filter(
            (entity) =>
              !removed.has(entity.id) &&
              !(isPartialAnnotation(entity) && removed.has(entity.reference))
          )
        );
      }),
    []
  );

  useEffect(() => {
    if (selectedScope.id !== IMPORTED.id) return;
    return onImportedCleared((ids) => {
      const cleared = new Set(ids);
      setEntities((current) => current.filter(({ id }) => !cleared.has(id)));
    });
  }, [selectedScope.id]);

  const retryList = useCallback(() => {
    abort();
    void requestEntities(selectedScopeRef.current);
  }, [abort, requestEntities]);

  const applyStartupResult = useCallback(
    (result: NonNullable<typeof snapshotResult>) => {
      if (
        !result.entities ||
        result.key !== resultKey ||
        result.platform !== platform
      )
        return false;
      abort();
      listLoading.current = false;
      setLoading(false);
      accept(result.entities);
      setSnapshotResult({ ...result, entities: undefined });
      return true;
    },
    [abort, accept, platform, resultKey]
  );

  return {
    retryList,
    indexProblem,
    indexBlocked,
    readFailed,
    applyStartupResult,
    appliedStartupView,
    smartFolderId,
    smartFolder,
    favoriteFolderId,
    folderUnavailable,
    scopeReady,
    scopeMissing,
    favoriteId,
    missing: smartFolder && {
      topicIds: topicsLoaded
        ? smartFolder.criteria.topicIds.filter(
            (id) => !topics.some((topic) => topic.id === id)
          )
        : [],
      tagIds: smartFolder.criteria.tagIds.filter(
        (id) => !tags.some((tag) => tag.id === id) || deleting.includes(id)
      ),
    },
    tagIds,
    historyPeriod,
    findVisitedAt,
    findVisitView,
    findImportedAt,
    historyOptions,
    filter,
    tags,
    renaming,
    deleting,
    merging,
    tagOptions: sortedTagOptions,
    favoriteHierarchy,
    resolvedFavorites,
    listedArticleId,
    topics: sortedTopics,
    feeds: sortedFeeds,
    loadingFeeds,
    missingFavorites,
    loading: loading || !scopeReady,
    refreshSpin,
    selectedScope,
    siteOptions,
    entities,
    filterByLibrary,
    libraryPending,
    topicSort,
    setTopicSort,
    initializing,
    indexReady,
    // An index that is not being opened will not settle the list by itself.
    liveRequestSettled: liveRequestSettled || (indexBlocked && !initializing),
    displayEntities,
    snapshotResult:
      snapshotResult?.key === resultKey &&
      snapshotResult.platform === platform &&
      !folderUnavailable
        ? snapshotResult
        : undefined,
    listLoading,
    handleRefresh,
    handleMarkEntriesRead,
    markEntriesRead,
    markListedEntriesRead,
    leavingIds,
    rowAfterRemoval,
    markEntryUnread,
  };
}
