import {
  historyCollection,
  historyPeriodId,
  standardHistoryPeriods,
  type HistoryPeriod,
  type HistoryPosition,
} from "../../readingHistory";
import { useHistoryNavigation } from "../../providers/HistoryNavigationContext";
import { onTrashEmptied } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import FeedsContext from "../../providers/FeedsContext";
import TopicsContext from "../../providers/TopicsContext";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { errorCode } from "../../platform/errors";
import { useShortcutTargets } from "../../hooks/useShortcutTargets";
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { onTopicEntityAdded } from "../../events/topicMembership";
import useAbortController from "../../hooks/useAbortController";
import useEntries from "../../hooks/useEntries";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import { useFeeds } from "../../hooks/useFeeds";
import { useMissingPins } from "../../hooks/useMissingPins";
import { usePinnedEntries } from "../../hooks/usePinnedEntries";
import useRouter from "../../hooks/useRouter";
import { useSites } from "../../hooks/useSites";
import { useTopics } from "../../hooks/useTopics";
import { usePlatform } from "../../platform/Platform";
import { useTags } from "../../providers/TagsContext";
import { ALL_ENTITIES, SHORTCUTS, TRASH } from "../../Shortcuts";
import { emptySite } from "../../sites";
import {
  isEntry,
  isFeed,
  isPartialAnnotation,
  isSite,
  isTopic,
  type Entry,
  type Filter,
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
import { mergeTopicAddition } from "../../utils/mergeTopicAddition";
import {
  matchesFilter,
  mergeNewFeedList,
  readNewFeedList,
  removeNewFeedList,
} from "./newFeedList";
import type { StartupView } from "./useRestoreStartupView";
import type { StartupCollection } from "./startupViewSnapshot";
import sortByTitle from "../../utils/sortByTitle";

type DataOptions = {
  startupView?: StartupView;
  newFeed?: NewFeedList;
  state: ReturnType<typeof useRouter>["state"];
  listFilter: Filter;
  readOnly: boolean;
  replaceAnnotationSelection: ReturnType<
    typeof useRouter
  >["replaceAnnotationSelection"];
};

export function useEntityListData({
  startupView,
  newFeed,
  state,
  listFilter,
  readOnly,
  replaceAnnotationSelection,
}: DataOptions) {
  const startup = useEmbeddingStartupState();
  const indexing = startup !== "disabled";
  const initializing = startup === "initializing";
  const [initializingAtMount] = useState(initializing);
  const [liveRequestSettled, setLiveRequestSettled] = useState(false);
  const deferStartupList =
    initializingAtMount && !liveRequestSettled && initializing;
  const semanticReady = startup === "available";
  const historyPeriod = state.historyPeriod;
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
          ].map(historyCollection)
        : [],
    [savedHistory?.enabled, savedHistory?.years]
  );
  const tagFilteringAvailable =
    startup === "available" && historyPeriod === undefined;
  const [filterTagIds, setFilterTagIds] = useState<string[]>([]);
  const activeFilterTagIds = tagFilteringAvailable ? filterTagIds : [];
  const filterTagKey = JSON.stringify(activeFilterTagIds);
  const queryTagIds: string[] = useMemo(
    () => JSON.parse(filterTagKey),
    [filterTagKey]
  );
  const listLoading = useRef(false);
  const tagSelectionKey = JSON.stringify(state.tagIds);
  const tagIds: string[] | undefined = useMemo(
    () =>
      tagSelectionKey === undefined ? undefined : JSON.parse(tagSelectionKey),
    [tagSelectionKey]
  );
  const hasSelectedTags = !!tagIds?.length;
  const filter =
    (hasSelectedTags || historyPeriod) &&
    (!listFilter || listFilter === "unread")
      ? "all"
      : listFilter;
  const { tags, renaming = [], deleting = [], merging = [] } = useTags();
  const tagOptions = useMemo(
    () =>
      [
        ...tags,
        ...(tagIds ?? [])
          .filter((id) => !tags.some((tag) => tag.id === id))
          .map((id) => ({ id, name: "Unavailable tag" })),
      ].sort((a, b) => a.name.localeCompare(b.name)),
    [tags, tagIds]
  );
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const pinnedEntries = usePinnedEntries();
  const { hierarchy: shortcutHierarchy, targets: shortcutTargets } =
    useShortcutTargets();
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
    pinnedSites = [],
    listSiteEntries,
  } = useSites(abortControllerRef);

  const {
    feeds,
    loading: loadingFeeds,
    refreshAllFeeds,
  } = useFeeds(abortControllerRef);

  const missingPins = useMissingPins(pinnedEntries, feeds, topics);
  const [loading, setLoading] = useState(false);
  const [refreshSpin, setRefreshSpin] = useState(false);

  const selectedScope = useMemo(
    () =>
      (historyPeriod && historyCollection(historyPeriod)) ||
      (tagIds !== undefined && {
        id: "__TAGS__",
        title: tagIds.length
          ? tagIds
              .map(
                (id) =>
                  tagOptions.find((tag) => tag.id === id)?.name ??
                  "Unavailable tag"
              )
              .join(" + ")
          : "All items", // TODO Make annotations taggable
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
          : pinnedEntries.find((entry) => entry.id === articleScopeId))) ||
      (feedId && feeds.find((f) => f.id === feedId)) ||
      (topicId && topics.find((t) => t.id === topicId)) ||
      (siteHostname &&
        ([...sites, ...pinnedSites].find((site) => site.id === siteHostname) ??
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
      pinnedEntries,
      feedId,
      topicId,
      siteHostname,
      shortcutId,
      feeds,
      topics,
      sites,
      pinnedSites,
    ]
  );

  const siteOptions = useMemo(() => {
    const options = new Map(
      [...sites, ...pinnedSites].map((site) => [site.id, site])
    );
    if (isSite(selectedScope)) options.set(selectedScope.id, selectedScope);
    return [...options.values()];
  }, [sites, pinnedSites, selectedScope]);

  const articleOptions = useMemo(
    () =>
      [
        ...pinnedEntries,
        ...(articleScopeId &&
        scopedArticle?.id === articleScopeId &&
        !pinnedEntries.some((entry) => entry.id === articleScopeId)
          ? [scopedArticle]
          : []),
      ].sort(sortByTitle),
    [pinnedEntries, articleScopeId, scopedArticle]
  );

  const feedsLoaded = useContext(FeedsContext)?.hasLoaded;
  const restoredScopeMissing = !!(
    startupView &&
    ((feedId && feedsLoaded && !isFeed(selectedScope)) ||
      (topicId && topicsLoaded && !isTopic(selectedScope)))
  );
  const pendingHistoryPage = useRef<HistoryPosition | undefined>(undefined);
  const { listEntries, listAllEntities, markEntriesRead } =
    useEntries(abortControllerRef);

  const {
    onFeedsRefreshed,
    onUnreadChanged,
    onBookmarkChanged,
    onAnnotationChanged,
    onAnnotationReplaced,
    onAnnotationRemoved,
    onEmbeddingsChanged,
  } = useEvents();

  const [snapshotResult, setSnapshotResult] = useState<{
    key: string;
    platform: typeof platform;
    collection: StartupCollection;
    entities?: ManagedEntity[];
    historyAfter?: HistoryPosition;
    nextHistoryPage?: HistoryPosition | null;
  }>();
  const [entities, setEntities] = useState<ManagedEntity[]>([]);
  const [filterText, setFilterText] = useState("");
  const [nextHistoryPage, setNextHistoryPage] =
    useState<HistoryPosition | null>(null);
  const [onFirstHistoryPage, setOnFirstHistoryPage] = useState(true);
  const historyQueryAt = useRef<string | null>(null);
  const historyText = historyPeriod ? filterText : "";
  const tagTextFilter =
    tagIds !== undefined || queryTagIds.length ? filterText : undefined;
  const [chosenTopicSort, setTopicSort] = useState<TopicSort>(
    semanticReady ? "relevance" : "timestamp"
  );
  if (!semanticReady && chosenTopicSort === "relevance")
    setTopicSort("timestamp");
  const topicSort = semanticReady ? chosenTopicSort : "timestamp";
  const [appliedStartupView, setAppliedStartupView] = useState<StartupView>();
  if (startupView && startupView !== appliedStartupView) {
    setAppliedStartupView(startupView);
    setFilterText(startupView.text);
    setFilterTagIds(startupView.filterTagIds);
    pendingHistoryPage.current = startupView.historyAfter;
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
    filterTagKey,
    tagSelectionKey,
    state.tagSelectionRevision,
    criteriaKey,
    statusUnavailable,
    topicSort,
    historyText,
    tagTextFilter,
  ]);
  const allEntitiesMergeRef = useRef({
    shortcutId,
    filter,
    filterText,
    hasTagFilter: !!queryTagIds.length,
  });
  allEntitiesMergeRef.current = {
    shortcutId,
    filter,
    filterText,
    hasTagFilter: !!queryTagIds.length,
  };

  const displayEntities = useMemo(() => {
    return entities.filter((entity) =>
      entityMatchesTextFilter(entity, filterText)
    );
  }, [entities, filterText]);

  const filterScopeTags = useCallback(
    async <T extends ManagedEntity>(
      signal: AbortSignal,
      entries: T[]
    ): Promise<T[]> => {
      if (!queryTagIds.length || !entries.length) return entries;
      const matches = await platform.listTagEntities(
        signal,
        queryTagIds,
        "all",
        entries.map((entity) => entity.id)
      );
      const ids = new Set(matches.map((entity) => entity.id));
      return entries.filter((entity) => ids.has(entity.id));
    },
    [platform, queryTagIds]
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
      }
      setScopedArticle(article);
      setEntities(next);
      setSnapshotResult({
        key: resultKey,
        platform,
        collection: { kind: "article", id: articleScopeId },
        entities: startupView ? next : undefined,
      });
    } catch (error) {
      if (!signal.aborted && articleScopeRef.current === articleScopeId)
        pushError(error);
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
    async (
      selectedList: ManagedEntity | Site,
      conflict = false,
      after: HistoryPosition | null = null
    ) => {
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
      const commit = async (
        entries: ManagedEntity[],
        collection: StartupCollection
      ) => {
        if (signal.aborted || request !== listRequestRef.current) return;
        if (selectedList.id !== TRASH.id)
          entries = await filterScopeTags(signal, entries);
        if (!signal.aborted && request === listRequestRef.current) {
          setEntities(entries);
          setSnapshotResult({
            key: resultKey,
            platform,
            collection,
            entities: startupView ? entries : undefined,
          });
        }
      };
      setLoading(true);
      listLoading.current = true;

      try {
        if (historyPeriod) {
          after ??= startupView ? (pendingHistoryPage.current ?? null) : null;
          pendingHistoryPage.current = undefined;
          if (!after || !historyQueryAt.current)
            historyQueryAt.current = new Date().toISOString();
          const page = await platform.listHistoryEntries(
            signal,
            historyPeriod,
            historyQueryAt.current,
            after,
            filter === "saved",
            historyText
          );
          if (!signal.aborted && request === listRequestRef.current) {
            setEntities(page.entries);
            setSnapshotResult({
              key: resultKey,
              platform,
              collection: {
                kind: "history",
                id: historyPeriodId(historyPeriod),
              },
              historyAfter: after ?? undefined,
              entities: startupView ? page.entries : undefined,
              nextHistoryPage: page.next,
            });
            setNextHistoryPage(page.next);
            setOnFirstHistoryPage(!after);
          }
        } else if (selectedList.id === TRASH.id) {
          await commit(await platform.listTrashedEntries(signal), {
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
            await commit(
              entities.filter((entity) =>
                filter === "unread"
                  ? isEntry(entity) && !!entity.isUnread
                  : filter === "saved"
                    ? isPartialAnnotation(entity) ||
                      (isEntry(entity) && !!entity.color)
                    : true
              ),
              { kind: "smartFolder", id: smartFolderId }
            );
          } catch (error) {
            if (errorCode(error) !== "smart-folder:missing-criteria")
              throw error;
            if (!signal.aborted && request === listRequestRef.current) {
              setUnavailableFolder(smartFolderId);
              setEntities([]);
              setSnapshotResult(undefined);
            }
          }
        } else if (indexing && tagIds !== undefined) {
          const entries = await platform.listTagEntities(
            signal,
            tagIds,
            filter ?? "unread"
          );
          await commit(entries, { kind: "tags", ids: tagIds });
        } else if (isFeed(selectedList)) {
          const returned = newFeedRef.current;
          if (
            returned?.list.feedId === selectedList.id &&
            returned.filter === filter
          ) {
            // Returned articles are unread and uncolored, so Saved matches none.
            await commit(filter === "saved" ? [] : returned.list.entries, {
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
              await commit(
                merged.entries.filter((entry) => matchesFilter(entry, filter)),
                { kind: "feed", id: selectedList.id }
              );
            } else {
              if (merged && library)
                void removeNewFeedList(library, selectedList.id);
              const entries = await listEntries(selectedList, filter);
              if (entries)
                await commit(entries, { kind: "feed", id: selectedList.id });
            }
          }
        } else if (indexing && isTopic(selectedList)) {
          const entities = conflict
            ? await platform.listTopicEntities(
                signal,
                selectedList.id,
                filter ?? "unread",
                topicSort
              )
            : await listTopicEntities(
                selectedList.id,
                filter ?? "unread",
                topicSort
              );
          if (entities)
            await commit(entities, { kind: "topic", id: selectedList.id });
        } else if (indexing && isSite(selectedList)) {
          const entries = await listSiteEntries(selectedList.id, filter);
          if (entries)
            await commit(entries, { kind: "site", id: selectedList.id });
        } else {
          const entries = await listAllEntities(filter);
          if (entries) await commit(entries, { kind: "all" });
        }
      } catch (error) {
        if (!signal.aborted && request === listRequestRef.current)
          pushError(
            conflict
              ? {
                  code: "app:error",
                  message: "Couldn’t reload the open topic.",
                  detail: String(error),
                }
              : error
          );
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
      filterScopeTags,
      platform,
      abortControllerRef,
      pushError,
      articleScopeId,
      requestArticleScope,
      filter,
      historyPeriod,
      historyText,
      listEntries,
      listTopicEntities,
      listSiteEntries,
      listAllEntities,
      topicSort,
      resultKey,
    ]
  );

  useEffect(() => {
    if (!historyPeriod) return;
    const subscription = platform.onReadingHistoryCleared(() => {
      setNextHistoryPage(null);
      setOnFirstHistoryPage(true);
      void requestEntities(selectedScope);
    });
    return () => {
      void subscription.then((dispose) => dispose()).catch(pushError);
    };
  }, [historyPeriod, platform, pushError, requestEntities, selectedScope]);

  const handleRefresh = useCallback(async () => {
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
    setRefreshSpin(true);
    try {
      await refreshAllFeeds();
    } finally {
      setRefreshSpin(false);
    }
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
    const ids = displayEntities.filter(isEntry).map((entry) => entry.id);
    if (ids.length) await markEntriesRead(ids);
  }, [displayEntities, markEntriesRead, readOnly, selectedScope.id]);

  const selectedScopeRef = useRef(selectedScope);
  selectedScopeRef.current = selectedScope;

  const mergeAddedTopicEntity = useCallback(
    async (changedTopicId: string, entityId: string) => {
      if (deferStartupList || changedTopicId !== topicId) return;
      const signal = abortControllerRef.current.signal;
      const request = listRequestRef.current;
      const authoritative = await listTopicEntities(
        changedTopicId,
        filter ?? "unread",
        topicSort
      );
      if (
        !authoritative ||
        signal.aborted ||
        request !== listRequestRef.current ||
        !isTopic(selectedScopeRef.current) ||
        selectedScopeRef.current.id !== changedTopicId
      )
        return;
      const filtered = await filterScopeTags(signal, authoritative).catch(
        (error) => {
          if (!signal.aborted) pushError(error);
          return undefined;
        }
      );
      if (
        !filtered ||
        signal.aborted ||
        request !== listRequestRef.current ||
        selectedScopeRef.current.id !== changedTopicId
      )
        return;
      setEntities((current) => mergeTopicAddition(current, filtered, entityId));
    },
    [
      deferStartupList,
      topicId,
      filter,
      topicSort,
      listTopicEntities,
      filterScopeTags,
      abortControllerRef,
      pushError,
    ]
  );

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
    tagTextFilter,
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
        "reference" in entity &&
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
          active.shortcutId === ALL_ENTITIES.id && !active.hasTagFilter,
          active.filter,
          active.filterText
        )
      );
      if (topicId) void mergeAddedTopicEntity(topicId, entity.id);
    });
  }, [
    onAnnotationChanged,
    topicId,
    mergeAddedTopicEntity,
    articleScopeId,
    requestArticleScope,
  ]);

  useEffect(() => {
    return onAnnotationReplaced(({ oldId, entity }) => {
      if (isPartialAnnotation(entity))
        replaceAnnotationSelection(oldId, entity);
      if (
        articleScopeId &&
        "reference" in entity &&
        entity.reference === articleScopeId
      ) {
        void requestArticleScope();
        return;
      }
      setEntities((prev) =>
        prev.map((value) => (value.id === oldId ? entity : value))
      );
    });
  }, [
    onAnnotationReplaced,
    articleScopeId,
    requestArticleScope,
    replaceAnnotationSelection,
  ]);

  useEffect(() => {
    return onAnnotationRemoved((id) => {
      replaceAnnotationSelection(id);
      if (articleScopeId) {
        void requestArticleScope();
        return;
      }
      setEntities((prev) => prev.filter((p) => p.id !== id));
    });
  }, [
    onAnnotationRemoved,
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
      onTopicEntityAdded(async ({ topicId: changedTopicId, entityId }) => {
        await mergeAddedTopicEntity(changedTopicId, entityId);
      }),
    [mergeAddedTopicEntity]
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

  const retryStartupList = useCallback(() => {
    abort();
    void requestEntities(
      selectedScopeRef.current,
      false,
      startupView?.historyAfter ?? null
    );
  }, [abort, requestEntities, startupView]);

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
      setEntities(result.entities);
      setSnapshotResult({ ...result, entities: undefined });
      if (result.collection.kind === "history") {
        setNextHistoryPage(result.nextHistoryPage ?? null);
        setOnFirstHistoryPage(!result.historyAfter);
      }
      return true;
    },
    [abort, platform, resultKey]
  );

  return {
    retryStartupList,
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
    filterTagIds,
    setFilterTagIds,
    tagFilteringAvailable,
    tagIds,
    hasSelectedTags,
    historyPeriod,
    nextHistoryPage,
    historyOptions,
    onFirstHistoryPage,
    goToFirstHistoryPage: () => requestEntities(selectedScope),
    goToNextHistoryPage: () =>
      nextHistoryPage && requestEntities(selectedScope, false, nextHistoryPage),
    filter,
    tags,
    renaming,
    deleting,
    merging,
    tagOptions,
    pinnedEntries,
    shortcutHierarchy,
    shortcutTargets,
    articleScopeId,
    feedId,
    topicId,
    siteHostname,
    topics,
    feeds,
    loadingFeeds,
    missingPins,
    loading,
    refreshSpin,
    selectedScope,
    siteOptions,
    articleOptions,
    entities,
    filterText,
    setFilterText,
    topicSort,
    setTopicSort,
    initializing,
    semanticReady,
    liveRequestSettled,
    displayEntities,
    snapshotResult:
      snapshotResult?.key === resultKey &&
      snapshotResult.platform === platform &&
      !folderUnavailable
        ? snapshotResult
        : undefined,
    queryTagIds,
    listLoading,
    handleRefresh,
    handleMarkEntriesRead,
  };
}
