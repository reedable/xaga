import {
  historyCollection,
  historyPeriodFromId,
  historyPeriodId,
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
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import {
  isIndexStatusError,
  useIndexReadErrors,
} from "../../hooks/useIndexReadErrors";
import FeedsContext from "../../providers/FeedsContext";
import TopicsContext from "../../providers/TopicsContext";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { errorCode } from "../../platform/errors";
import type { CollectionFilter } from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useTagCounts } from "../../providers/TagCountsContext";
import { findCounts } from "../../utils/collectionCounts";
import { useResolvedFavorites } from "../../hooks/useResolvedFavorites";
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
import { ALL_ENTITIES, IMPORTED, SHORTCUTS, TRASH } from "../../Shortcuts";
import { emptySite } from "../../sites";
import {
  isEntry,
  isFeed,
  isPartialAnnotation,
  isSite,
  isTopic,
  type Entry,
  type Filter,
  type ListEntity,
  type ManagedEntity,
  type NewFeedList,
  type Site,
  type TopicSort,
} from "../../types";
import { articleScopeEntities } from "../../utils/articleScopeEntities";
import {
  entityMatchesTextFilter,
  mergeAllEntitiesAnnotationChange,
} from "../../utils/mergeAllEntitiesAnnotationChange";
import {
  matchesFilter,
  mergeNewFeedList,
  readNewFeedList,
  removeNewFeedList,
} from "./newFeedList";
import type { StartupView } from "./useRestoreStartupView";
import type { StartupCollection } from "./startupViewSnapshot";
import { sortCollections } from "../../utils/collectionCounts";
import sortByTitle from "../../utils/sortByTitle";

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
  // Back, Forward and opening an article restore the route as a new object; keep
  // the period while its ID is unchanged so the open list is not read again.
  const historyPeriodKey =
    state.historyPeriod && historyPeriodId(state.historyPeriod);
  const historyPeriod = useMemo(
    () =>
      historyPeriodKey ? historyPeriodFromId(historyPeriodKey) : undefined,
    [historyPeriodKey]
  );
  const savedHistory = useHistoryNavigation();
  const historyOptions = useMemo(
    () =>
      savedHistory?.enabled
        ? [
            ...standardHistoryPeriods,
            ...savedHistory.years.map((year): HistoryPeriod => ({
              type: "year",
              year,
            })),
          ].map((period) => historyCollection(period))
        : [],
    [savedHistory?.enabled, savedHistory?.years]
  );
  const listLoading = useRef(false);
  const tagSelectionKey = JSON.stringify(state.tagIds);
  const tagIds: string[] | undefined = useMemo(
    () =>
      tagSelectionKey === undefined ? undefined : JSON.parse(tagSelectionKey),
    [tagSelectionKey]
  );
  const { tags, renaming = [], deleting = [], merging = [] } = useTags();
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
  const sortedTagOptions = useMemo(
    () =>
      sortCollections(
        withMatchCounts(tagOptions, libraryMatches?.tags).map((tag) => ({
          ...tag,
          ...findCounts(tagCounts, tag.id),
          title: tag.title,
        })),
        countKind
      ),
    [tagOptions, tagCounts, countKind, libraryMatches]
  );
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const reportIndexError = useIndexReadErrors();
  const favoriteEntries = useFavoriteEntries();
  const { hierarchy: favoriteHierarchy, targets: resolvedFavorites } =
    useResolvedFavorites();
  const { articleScopeId } = state;
  const [scopedArticle, setScopedArticle] = useState<Entry | null>(null);
  const articleRequestRef = useRef(0);
  const listRequestRef = useRef(0);
  const articleStateRef = useRef<{ version: number; entry?: Entry }>({
    version: 0,
  });
  const articleScopeRef = useRef(articleScopeId);
  articleScopeRef.current = articleScopeId;
  const { feedId, topicId, shortcutId } = state;
  const { siteHostname, smartFolderId } = state;
  const smartFolders = useSmartFolders();
  const smartFolder = smartFolders.folders.find(
    (folder) => folder.id === smartFolderId
  );
  const criteriaKey = JSON.stringify(smartFolder?.criteria);
  const statusUnavailable = !!(
    smartFolderId && smartFolders.status.get(smartFolderId)?.unavailable
  );
  const [unavailableFolder, setUnavailableFolder] = useState<string>();
  const topicsLoaded = useContext(TopicsContext)?.hasLoaded !== false;
  const folderUnavailable =
    statusUnavailable ||
    (!!smartFolderId && unavailableFolder === smartFolderId);
  const [abort, abortControllerRef] = useAbortController();
  const { topics, listTopicEntities } = useTopics(abortControllerRef);
  const {
    sites,
    favoriteSites = [],
    listSiteEntries,
  } = useSites(abortControllerRef);

  const {
    feeds,
    loading: loadingFeeds,
    refreshing: refreshSpin,
    refreshAllFeeds,
  } = useFeeds(abortControllerRef);

  const countedTopics = useMatchCounted(topics, "topics");
  const countedFeeds = useMatchCounted(feeds, "feeds");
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

  const selectedScope = useMemo(
    () =>
      (historyPeriod && historyCollection(historyPeriod)) ||
      (tagIds !== undefined && {
        id: "__TAGS__",
        title: tagIds.length
          ? tagIds
              .map(
                (id) =>
                  tagOptions.find((tag) => tag.id === id)?.title ??
                  "Unavailable Tag"
              )
              .join(" + ")
          : "All Items", // TODO Make annotations taggable
        createdAt: new Date(0).toISOString(),
      }) ||
      (smartFolderId && {
        id: smartFolderId,
        title: smartFolder?.name ?? "Smart Folder",
        createdAt: new Date(0).toISOString(),
      }) ||
      (articleScopeId &&
        (scopedArticle?.id === articleScopeId
          ? scopedArticle
          : favoriteEntries.find((entry) => entry.id === articleScopeId))) ||
      (feedId && feeds.find((f) => f.id === feedId)) ||
      (topicId && topics.find((t) => t.id === topicId)) ||
      (siteHostname &&
        ([...sites, ...favoriteSites].find(
          (site) => site.id === siteHostname
        ) ??
          emptySite(siteHostname))) ||
      (shortcutId && SHORTCUTS.find((s) => s.id === shortcutId)) ||
      ALL_ENTITIES,
    [
      historyPeriod,
      tagIds,
      tagOptions,
      smartFolderId,
      smartFolder?.name,
      articleScopeId,
      scopedArticle,
      favoriteEntries,
      feedId,
      topicId,
      siteHostname,
      shortcutId,
      feeds,
      topics,
      sites,
      favoriteSites,
    ]
  );

  const siteOptions = useMemo(() => {
    const options = new Map(
      [...sites, ...favoriteSites].map((site) => [site.id, site])
    );
    if (isSite(selectedScope)) options.set(selectedScope.id, selectedScope);
    return sortCollections(
      withMatchCounts([...options.values()], libraryMatches?.sites),
      countKind
    );
  }, [sites, favoriteSites, selectedScope, countKind, libraryMatches]);

  const articleOptions = useMemo(
    () =>
      [
        ...favoriteEntries,
        ...(articleScopeId &&
        scopedArticle?.id === articleScopeId &&
        !favoriteEntries.some((entry) => entry.id === articleScopeId)
          ? [scopedArticle]
          : []),
      ].sort(sortByTitle),
    [favoriteEntries, articleScopeId, scopedArticle]
  );

  const feedsLoaded = useContext(FeedsContext)?.hasLoaded;
  const restoredScopeMissing = !!(
    startupView &&
    ((feedId && feedsLoaded && !isFeed(selectedScope)) ||
      (topicId && topicsLoaded && !isTopic(selectedScope)))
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
    collection: StartupCollection;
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
        (findSavedVisitView?.(entryId, visit.visitedAt) ?? visit.articleView)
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
    historyPeriod && historyPeriodId(historyPeriod),
    feedId,
    topicId,
    siteHostname,
    shortcutId,
    smartFolderId,
    articleScopeId,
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
    !historyPeriod && !articleScopeId && shortcutId !== TRASH.id;
  // Vectors decide which items belong to a Topic.
  const problem = useIndexProblem(
    topicId || smartFolder?.criteria.topicIds.length ? "vectors" : "rows"
  );
  const indexProblem = indexBacked ? problem : undefined;
  const indexBlocked = !!indexProblem && indexProblem !== "incomplete";
  // Which list is open, whatever the index can currently do for it.
  const listKey = JSON.stringify([
    historyPeriodKey,
    feedId,
    topicId,
    siteHostname,
    shortcutId,
    smartFolderId,
    articleScopeId,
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
  const accept = useCallback(
    (values: ManagedEntity[]) => {
      setEntities(values);
      setAcceptedList(listKey);
      setFailedList(undefined);
    },
    [listKey]
  );
  const allEntitiesMergeRef = useRef({ shortcutId, filter });
  allEntitiesMergeRef.current = { shortcutId, filter };

  // The library filter applies to Collections, not Trash or an article's items.
  const libraryScoped = !articleScopeId && state.shortcutId !== TRASH.id;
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

  const requestArticleScope = useCallback(async () => {
    if (!articleScopeId || deferStartupList) return;
    const version = ++articleRequestRef.current;
    const stateVersion = articleStateRef.current.version;
    const signal = abortControllerRef.current.signal;
    setLoading(true);
    listLoading.current = true;
    try {
      const article = await platform.readArticleScope(signal, articleScopeId);
      const next = await articleScopeEntities(article, (id, refs) =>
        platform.readEntryImages(signal, id, refs)
      );
      if (
        signal.aborted ||
        version !== articleRequestRef.current ||
        articleScopeRef.current !== articleScopeId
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
        collection: { kind: "article", id: articleScopeId },
        entities: startupView ? next : undefined,
      });
    } catch (error) {
      if (!signal.aborted && articleScopeRef.current === articleScopeId) {
        setFailedList(listKey);
        pushError(error);
      }
    } finally {
      if (
        !signal.aborted &&
        version === articleRequestRef.current &&
        articleScopeRef.current === articleScopeId
      ) {
        listLoading.current = false;
        setLoading(false);
        setLiveRequestSettled(true);
      }
    }
  }, [
    articleScopeId,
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
    async (selectedList: ManagedEntity | Site, conflict = false) => {
      const shown = newFeedRef.current;
      if (
        shown &&
        !(isFeed(selectedList) && selectedList.id === shown.list.feedId)
      )
        newFeedRef.current = undefined;
      if (deferStartupList) return;
      if (
        startupView &&
        ((feedId && !isFeed(selectedList)) ||
          (topicId && !isTopic(selectedList)))
      )
        return;
      if (indexing && articleScopeId) {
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
      const commit = (entries: ListEntity[], collection: StartupCollection) => {
        if (signal.aborted || request !== listRequestRef.current) return;
        setVisits(new Map());
        accept(entries);
        setSnapshotResult({
          key: resultKey,
          platform,
          collection,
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
            setVisits(new Map(visited.map((value) => [value.entry.id, value])));
            accept(historyEntries);
            setSnapshotResult({
              key: resultKey,
              platform,
              collection: {
                kind: "history",
                id: historyPeriodId(historyPeriod),
              },
              entities: startupView ? historyEntries : undefined,
            });
          }
        } else if (selectedList.id === IMPORTED.id) {
          const imported = await platform.listImportedEntries(signal, filter);
          if (!signal.aborted && request === listRequestRef.current)
            setImportDates(
              new Map(
                imported.map(({ entry, importedAt }) => [entry.id, importedAt])
              )
            );
          commit(
            imported.map(({ entry }) => entry),
            { kind: "imported" }
          );
        } else if (selectedList.id === TRASH.id) {
          commit(await platform.listTrashedEntries(signal), {
            kind: "trash",
          });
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
              { kind: "smartFolder", id: smartFolderId }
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
        } else if (indexing && tagIds !== undefined) {
          const entries = await platform.listTagEntities(
            signal,
            tagIds,
            filter
          );
          commit(entries, { kind: "tags", ids: tagIds });
        } else if (isFeed(selectedList)) {
          const returned = newFeedRef.current;
          if (
            returned?.list.feedId === selectedList.id &&
            returned.filter === filter &&
            filter !== "saved"
          ) {
            commit(returned.list.entries, {
              kind: "feed",
              id: selectedList.id,
            });
          } else {
            newFeedRef.current = undefined;
            // A feed added moments ago may not be fully indexed. Its saved articles
            // fill in for the ones the index lacks until it has them all.
            const library = indexing ? await platform.getLibrary() : undefined;
            const saved = library
              ? await readNewFeedList(library, selectedList.id)
              : undefined;
            const indexed = saved
              ? await listEntries(selectedList, "all")
              : undefined;
            const merged =
              saved && indexed
                ? mergeNewFeedList(indexed.filter(isEntry), saved)
                : undefined;
            if (merged && !merged.complete) {
              commit(
                merged.entries.filter((entry) => matchesFilter(entry, filter)),
                { kind: "feed", id: selectedList.id }
              );
            } else {
              if (merged && library)
                void removeNewFeedList(library, selectedList.id);
              const entries = await listEntries(selectedList, filter);
              if (entries)
                commit(entries, { kind: "feed", id: selectedList.id });
            }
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
          if (entities)
            commit(entities, { kind: "topic", id: selectedList.id });
        } else if (indexing && isSite(selectedList)) {
          const entries = await listSiteEntries(selectedList.id, filter);
          if (entries) commit(entries, { kind: "site", id: selectedList.id });
        } else {
          const entries = await listAllEntities(filter);
          if (entries) commit(entries, { kind: "all" });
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
      feedId,
      topicId,
      smartFolderId,
      tagIds,
      platform,
      abortControllerRef,
      pushError,
      articleScopeId,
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
      (smartFolderId && readOnly)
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

  const selectedScopeRef = useRef(selectedScope);
  selectedScopeRef.current = selectedScope;

  const restoredScopeId = startupView ? selectedScope.id : undefined;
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
    restoredScopeId,
    tagSelectionKey,
    state.tagSelectionRevision,
    articleScopeId,
    feedId,
    topicId,
    siteHostname,
    shortcutId,
    smartFolderId,
    criteriaKey,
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
        if (kind === "entry" && id === articleScopeId) {
          void requestArticleScope();
        } else if (kind === "topic") {
          const scope = selectedScopeRef.current;
          if (isTopic(scope) && scope.id === id)
            void requestEntities(scope, true);
        }
      }),
    [articleScopeId, requestArticleScope, requestEntities]
  );

  useEffect(() => {
    return onEmbeddingsChanged(() => {
      if (siteHostname) void requestEntities(selectedScopeRef.current);
    });
  }, [onEmbeddingsChanged, requestEntities, siteHostname]);

  useEffect(() => {
    return onUnreadChanged((entries) => {
      const changes = new Map(entries.map((entry) => [entry.id, entry]));
      const scopedEntry = changes.get(articleScopeRef.current ?? "");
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
      if (entry.id === articleScopeRef.current) {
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
        articleScopeId &&
        isPartialAnnotation(entity) &&
        entity.reference === articleScopeId
      ) {
        void requestArticleScope();
        return;
      }
      const active = allEntitiesMergeRef.current;
      setEntities((current) =>
        mergeAllEntitiesAnnotationChange(
          current,
          entity,
          active.shortcutId === ALL_ENTITIES.id,
          active.filter
        )
      );
    });
  }, [onAnnotationChanged, articleScopeId, requestArticleScope]);

  useEffect(() => {
    return onAnnotationReplaced(({ oldId, entity }) => {
      if (isPartialAnnotation(entity))
        replaceAnnotationSelection(oldId, entity);
      if (
        articleScopeId &&
        isPartialAnnotation(entity) &&
        entity.reference === articleScopeId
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
    articleScopeId,
    requestArticleScope,
    replaceAnnotationSelection,
  ]);

  useEffect(() => {
    return onAnnotationDeleted((id) => {
      replaceAnnotationSelection(id);
      if (articleScopeId) {
        void requestArticleScope();
        return;
      }
      setEntities((prev) => prev.filter((p) => p.id !== id));
    });
  }, [
    onAnnotationDeleted,
    articleScopeId,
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
    folderUnavailable,
    restoredScopeMissing,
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
    favoriteEntries,
    favoriteHierarchy,
    resolvedFavorites,
    articleScopeId,
    feedId,
    topicId,
    siteHostname,
    topics: sortedTopics,
    feeds: sortedFeeds,
    loadingFeeds,
    missingFavorites,
    loading,
    refreshSpin,
    selectedScope,
    siteOptions,
    articleOptions,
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
    markEntryUnread,
  };
}
