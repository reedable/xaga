import { onArticleMoved, onTrashEmptied } from "../../events/trash";
import { SavedStartupList } from "./SavedStartupList";
import { matchesStartupViewport } from "./startupViewSnapshot";
import type { StartupView } from "./useRestoreStartupView";
import { useEntityListData } from "./useEntityListData";
import { useStartupViewSnapshot } from "./useStartupViewSnapshot";
import { EmptyTrashButton } from "./EmptyTrashButton";
import { EntityListHeader } from "./EntityListHeader";
import { EntityListRow } from "./EntityListRow";
import { useReadingPane } from "../../providers/ReadingPaneContext";
import { pinKey } from "../../pins";
import { shortcutReference } from "../../utils/projectPinTree";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import {
  Button,
  Collapse,
  LinearProgress,
  Tooltip,
  Typography,
  type SelectChangeEvent,
  Alert,
} from "@mui/material";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
} from "react";
import { Virtuoso, type ListRange, type VirtuosoHandle } from "react-virtuoso";
import { useLocation, useNavigate, useNavigationType } from "react-router-dom";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import useRouter from "../../hooks/useRouter";
import { SHORTCUTS, TRASH } from "../../Shortcuts";
import {
  isFilter,
  isFeed,
  isManagedCollection,
  isPartialAnnotation,
  isSite,
  isTopic,
  type Feed,
  type Filter,
  type NewFeedList,
  type Site,
  type Topic,
} from "../../types";
import cx from "../../utils/cx";
import css from "./EntityList.module.css";

function registerReturnFocus(
  ref: React.RefObject<(() => void) | null>,
  restore: () => void
) {
  ref.current = restore;
  return () => {
    if (ref.current === restore) ref.current = null;
  };
}

function getEmptyMessage(filter: Filter, filterText: string): string {
  const label = filter === "all" ? "items" : `${filter} items`;
  return filterText ? `No ${label} match "${filterText}"` : `No ${label}`;
}

export type StartupListStatus =
  | { kind: "checking" }
  | { kind: "update"; apply: () => void };

const checkingStartupList: StartupListStatus = { kind: "checking" };

type EntityListProps = {
  startupView?: StartupView;
  newFeed?: NewFeedList;
  onStartupStatusChange?: (status?: StartupListStatus) => void;
  filter: Filter;
  onFilterChange: (filter: Filter) => void;
  className?: string;
  isSelectableHeader: boolean;
  onEditFeed: (feed: Feed) => void;
  onEditTopic: (topic: Topic) => void;
  onEditSite?: (site: Site) => void;
};

export function EntityList({
  startupView,
  newFeed,
  onStartupStatusChange,
  filter: collectionFilter,
  onFilterChange,
  className,
  isSelectableHeader,
  onEditFeed,
  onEditTopic,
  onEditSite,
}: EntityListProps) {
  const readingPane = useReadingPane();
  const headerRef = useRef<HTMLDivElement>(null);
  const readOnly = useLibraryReadOnly();
  const location = useLocation();
  const navigationType = useNavigationType();
  const lastLocationKey = useRef(location.key);
  const lastSavedReplay = useRef<number | undefined>(undefined);
  const pendingHistorySelection = useRef<string | undefined>(undefined);
  const {
    clearDeletedArticle,
    selectEntity,
    selectSavedArticle,
    selectCollection,
    selectShortcut,
    selectShortcutTarget,
    selectArticleScope,
    replaceAnnotationSelection,
    state,
    selectTags,
    leaveSmartFolder,
    selectHistoryPeriod,
  } = useRouter();
  const navigate = useNavigate();
  const smartFolders = useSmartFolders();
  const { smartFolderId } = state;
  // A Smart Folder opens at All and leaves the other collections' filter alone.
  const [smartFilter, setSmartFilter] = useState<{
    id?: string;
    filter: Filter;
  }>({ id: smartFolderId, filter: "all" });
  const [appliedStartupFilter, setAppliedStartupFilter] =
    useState<StartupView>();
  if (smartFilter.id !== smartFolderId)
    setSmartFilter({ id: smartFolderId, filter: "all" });
  const listFilter = smartFolderId ? smartFilter.filter : collectionFilter;
  const removedFolder = (id: string | undefined) =>
    !!id &&
    smartFolders.hasLoaded &&
    !smartFolders.folders.some((folder) => folder.id === id);
  const openFolderRemoved = removedFolder(smartFolderId);
  useEffect(() => {
    if (openFolderRemoved) leaveSmartFolder();
  }, [openFolderRemoved, leaveSmartFolder]);
  const [headerOpen, setHeaderOpen] = useState(false);
  const [historyFilter, setHistoryFilter] = useState<Filter>();
  if (startupView && startupView !== appliedStartupFilter) {
    setAppliedStartupFilter(startupView);
    if (startupView.collection.kind === "smartFolder")
      setSmartFilter({
        id: smartFolderId,
        filter: startupView.filter ?? "all",
      });
    if (startupView.collection.kind === "history")
      setHistoryFilter(startupView.filter);
  }
  const [trashState, setTrashState] = useState<Record<string, boolean>>({});
  useEffect(() => {
    const stopMoved = onArticleMoved((article) =>
      setTrashState((current) => ({
        ...current,
        [article.id]: !!article.isTrashed,
      }))
    );
    const stopEmptied = onTrashEmptied((ids) =>
      setTrashState((current) => {
        const next = { ...current };
        for (const id of ids) delete next[id];
        return next;
      })
    );
    return () => {
      stopMoved();
      stopEmptied();
    };
  }, []);
  const selectedEntityId =
    state.annotationId ??
    state.entryId ??
    startupView?.selection?.annotationId ??
    startupView?.selection?.articleId;
  const data = useEntityListData({
    startupView,
    newFeed,
    state,
    listFilter: state.historyPeriod
      ? (historyFilter ?? listFilter)
      : listFilter,
    readOnly,
    replaceAnnotationSelection,
  });
  const [dismissedStartupView, dismissStartupView] = useState(false);
  const [comparison, setComparison] = useState<
    | { kind: "match" }
    | { kind: "different"; fresh: NonNullable<typeof data.snapshotResult> }
  >();
  const [liveAnchor, setLiveAnchor] = useState<string>();
  const savedAnchor = useRef<string | undefined>(undefined);
  const startupContextApplied =
    startupView &&
    startupView === appliedStartupFilter &&
    startupView === data.appliedStartupView;
  const startupFiltersMatch =
    startupView &&
    (!startupView.filter || data.filter === startupView.filter) &&
    data.filterText === startupView.text &&
    JSON.stringify(data.filterTagIds) ===
      JSON.stringify(startupView.filterTagIds) &&
    // Startup keeps Topics on Most recent until the user changes the sort.
    (startupView.collection.kind !== "topic" || data.topicSort === "timestamp");

  if (!dismissedStartupView && startupContextApplied && !startupFiltersMatch)
    dismissStartupView(true);
  const savedView =
    !dismissedStartupView && startupFiltersMatch && startupContextApplied
      ? startupView
      : undefined;
  const { applyStartupResult, snapshotResult: fresh } = data;
  if (
    savedView &&
    fresh?.entities &&
    !comparison &&
    JSON.stringify(data.queryTagIds) ===
      JSON.stringify(savedView.filterTagIds) &&
    JSON.stringify(fresh.collection) === JSON.stringify(savedView.collection)
  ) {
    setComparison(
      matchesStartupViewport(savedView, fresh.entities)
        ? { kind: "match" }
        : { kind: "different", fresh }
    );
  } else if (comparison && !savedView) {
    setComparison(undefined);
  }

  const [initializingAtMount] = useState(data.initializing);
  const startupPending =
    !data.restoredScopeMissing &&
    (savedView
      ? !comparison && (!data.liveRequestSettled || data.loading)
      : initializingAtMount && !data.liveRequestSettled);
  const showingStartupView = !!savedView || startupPending;

  const applyUpdate = useCallback(() => {
    if (
      !savedView ||
      comparison?.kind !== "different" ||
      !applyStartupResult(comparison.fresh)
    )
      return;
    setLiveAnchor(savedAnchor.current ?? savedView.anchor);
    dismissStartupView(true);
    if (
      document.activeElement?.getAttribute("aria-label") === "Show updated list"
    )
      headerRef.current?.focus({ preventScroll: true });
  }, [applyStartupResult, comparison, savedView]);
  const hasStartupUpdate = !!savedView && comparison?.kind === "different";
  const startupStatus = useMemo<StartupListStatus | undefined>(() => {
    if (startupPending) return checkingStartupList;
    if (hasStartupUpdate) return { kind: "update", apply: applyUpdate };
  }, [applyUpdate, hasStartupUpdate, startupPending]);
  useLayoutEffect(() => {
    onStartupStatusChange?.(startupStatus);
    return () => onStartupStatusChange?.(undefined);
  }, [onStartupStatusChange, startupStatus]);

  const recordViewport = useStartupViewSnapshot(
    data,
    state,
    !showingStartupView
  );
  const handleLiveRange = useCallback(
    (range: ListRange) => {
      recordViewport(range);
      setLiveAnchor(undefined);
    },
    [recordViewport]
  );
  const handleSavedRange = useCallback(
    (range: ListRange) => {
      savedAnchor.current = savedView?.rows[range.startIndex]?.id;
    },
    [savedView]
  );
  const {
    tagIds,
    filter,
    pinnedEntries,
    shortcutTargets,
    articleScopeId,
    feedId,
    topicId,
    siteHostname,
    smartFolder,
    folderUnavailable,
    missing,
    topics,
    feeds,
    loadingFeeds,
    loading,
    selectedScope,
    siteOptions,
    entities,
    filterText,
    displayEntities,
    listLoading,
    handleMarkEntriesRead,
    historyPeriod,
    historyOptions,
    nextHistoryPage,
    onFirstHistoryPage,
    goToFirstHistoryPage,
    goToNextHistoryPage,
  } = data;

  // Virtuoso only renders on-screen rows, so moving the selection off-screen
  // requires an imperative scroll to bring the target row into view before it
  // can receive DOM focus. itemRefs holds the focusable node of each rendered
  // row, keyed by entity id.
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemRefs = useRef(new Map<string, HTMLDivElement>());

  const { setEditing } = smartFolders;
  const handleEdit = useMemo(() => {
    if (smartFolder) return () => setEditing(smartFolder);
    if (isSite(selectedScope)) return () => onEditSite?.(selectedScope);
    if (!isManagedCollection(selectedScope)) return undefined;
    if (isFeed(selectedScope)) return () => onEditFeed(selectedScope);
    if (isTopic(selectedScope)) return () => onEditTopic(selectedScope);
    return undefined;
  }, [
    smartFolder,
    setEditing,
    selectedScope,
    onEditFeed,
    onEditTopic,
    onEditSite,
  ]);

  const activePinKey = articleScopeId
    ? `pin:entry:${articleScopeId}`
    : smartFolderId
      ? `pin:smart-folder:${smartFolderId}`
      : feedId
        ? `pin:feed:${feedId}`
        : topicId
          ? `pin:topic:${topicId}`
          : siteHostname
            ? `pin:site:${siteHostname}`
            : undefined;
  const scopeValues = [
    articleScopeId ? `article:${articleScopeId}` : selectedScope.id,
  ];
  if (
    activePinKey &&
    shortcutTargets.some(
      (target) => `pin:${pinKey(shortcutReference(target))}` === activePinKey
    )
  ) {
    scopeValues.push(activePinKey);
  }
  const headerValues =
    tagIds !== undefined
      ? tagIds.length
        ? tagIds.map((id) => `tag:${id}`)
        : ["tags:all"]
      : scopeValues;
  const handleCollectionChange = (event: SelectChangeEvent<string[]>) => {
    const values =
      typeof event.target.value === "string"
        ? event.target.value.split(",")
        : event.target.value;
    const id =
      values.find((value) => !headerValues.includes(value)) ??
      headerValues.find((value) => !values.includes(value));
    if (!id) return;
    if (id === "tags:all") {
      selectTags([]);
      return;
    }
    if (id.startsWith("tag:")) {
      selectTags(
        values
          .filter((value) => value.startsWith("tag:"))
          .map((value) => value.slice(4))
      );
      return;
    }
    setHeaderOpen(false);
    if (id.startsWith("pin:")) {
      const target = shortcutTargets.find(
        (target) => `pin:${pinKey(shortcutReference(target))}` === id
      );
      if (target) selectShortcutTarget(target);
      return;
    }
    const article = pinnedEntries.find((entry) => `article:${entry.id}` === id);
    if (article) {
      selectArticleScope(article);
      return;
    }
    const history = historyOptions.find((option) => option.id === id);
    if (history) {
      selectHistoryPeriod(history.historyPeriod);
      return;
    }
    const shortcut = SHORTCUTS.find((entity) => entity.id === id);
    if (shortcut) {
      selectShortcut(shortcut);
      return;
    }
    const collection = [...topics, ...feeds, ...siteOptions].find(
      (entity) => entity.id === id
    );
    if (collection) selectCollection(collection);
  };

  const returnFocus = readingPane?.returnFocus;
  useEffect(() => {
    if (!returnFocus) return;
    const restore = () => {
      if (showingStartupView) {
        headerRef.current?.focus({ preventScroll: true });
        return;
      }
      const index = displayEntities.findIndex(
        (entity) => entity.id === state.entryId
      );
      if (index < 0) {
        headerRef.current?.focus({ preventScroll: true });
        return;
      }
      const focus = () =>
        (
          itemRefs.current.get(displayEntities[index].id) ?? headerRef.current
        )?.focus({ preventScroll: true });
      if (itemRefs.current.has(displayEntities[index].id)) focus();
      else
        virtuosoRef.current?.scrollIntoView({
          index,
          behavior: "auto",
          done: focus,
        });
    };
    return registerReturnFocus(returnFocus, restore);
  }, [returnFocus, displayEntities, state.entryId, showingStartupView]);

  // Up/Down move the selection to the adjacent visible entity, clamped at both
  // ends (no wrap). Selecting reuses selectEntity, so it loads the entity's content
  // and pushes history exactly like a click; the newly selected row is then
  // scrolled into view and given DOM focus so keyboard operation can continue
  // from there (WCAG 2.1.1).
  const handleEntityKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;

      const currentIndex = displayEntities.findIndex(
        (i) => itemRefs.current.get(i.id) === e.currentTarget
      );
      if (currentIndex === -1) return;

      const nextIndex = currentIndex + (e.key === "ArrowDown" ? 1 : -1);
      if (nextIndex < 0 || nextIndex >= displayEntities.length) return;

      e.preventDefault();
      const next = displayEntities[nextIndex];
      if (historyPeriod) selectEntity(next, state.feedId, true);
      else selectEntity(next, state.feedId);
      virtuosoRef.current?.scrollIntoView({
        index: nextIndex,
        behavior: "auto",
        done: () => itemRefs.current.get(next.id)?.focus(),
      });
    },
    [displayEntities, selectEntity, state.feedId, historyPeriod]
  );

  const handleFilter = useCallback(
    (_event: MouseEvent<HTMLElement>, value: string) => {
      if (!isFilter(value)) return;
      if (smartFolderId) setSmartFilter({ id: smartFolderId, filter: value });
      else if (state.historyPeriod) setHistoryFilter(value);
      else onFilterChange(value);
    },
    [onFilterChange, smartFolderId, state.historyPeriod]
  );

  const historyIndex = useRef(0);
  const skippedKey = useRef("");
  const savedFolderRemoved = removedFolder(
    (location.state as { smartFolderId?: string } | null)?.smartFolderId
  );
  useEffect(() => {
    const index = (window.history.state as { idx?: number } | null)?.idx ?? 0;
    const direction = index < historyIndex.current ? -1 : 1;
    historyIndex.current = index;
    if (
      navigationType === "POP" &&
      savedFolderRemoved &&
      skippedKey.current !== location.key
    ) {
      skippedKey.current = location.key;
      navigate(direction);
    }
  }, [location.key, navigationType, savedFolderRemoved, navigate]);

  useEffect(() => {
    if (lastLocationKey.current !== location.key) {
      lastLocationKey.current = location.key;
      const savedReplay =
        state.localHistoryReplay &&
        state.openingRevision !== lastSavedReplay.current;
      if (savedReplay) lastSavedReplay.current = state.openingRevision;
      if (navigationType === "POP" || savedReplay)
        pendingHistorySelection.current = selectedEntityId;
      // Reader URL/presentation replacements may arrive while the list loads.
      else if (
        navigationType === "PUSH" ||
        pendingHistorySelection.current !== selectedEntityId
      )
        pendingHistorySelection.current = undefined;
    }
    const id = pendingHistorySelection.current;
    if (!id || listLoading.current) return;
    pendingHistorySelection.current = undefined;
    const index = displayEntities.findIndex((entity) => entity.id === id);
    if (index !== -1)
      virtuosoRef.current?.scrollIntoView({ index, behavior: "auto" });
  }, [
    listLoading,
    location.key,
    navigationType,
    state.localHistoryReplay,
    state.openingRevision,
    selectedEntityId,
    displayEntities,
    loading,
  ]);

  return (
    <div className={cx(className, css.EntityList)}>
      <EntityListHeader
        data={data}
        headerRef={headerRef}
        readOnly={readOnly}
        isSelectableHeader={isSelectableHeader}
        handleEdit={handleEdit}
        headerOpen={headerOpen}
        setHeaderOpen={setHeaderOpen}
        headerValues={headerValues}
        handleCollectionChange={handleCollectionChange}
        handleFilter={handleFilter}
      />

      {showingStartupView &&
        (savedView ? (
          <SavedStartupList
            snapshot={savedView}
            onRangeChanged={handleSavedRange}
            retry={
              !startupPending && !comparison ? data.retryStartupList : undefined
            }
            apply={
              hasStartupUpdate && (readOnly || isSelectableHeader)
                ? applyUpdate
                : undefined
            }
            selectedId={selectedEntityId}
            onOpen={(row) =>
              selectSavedArticle(
                row.articleId,
                row.kind === "annotation" ? row.id : undefined,
                savedView.collection.kind === "feed"
                  ? savedView.collection.id
                  : undefined
              )
            }
          />
        ) : (
          <div role="status" className={cx(css.List, css.Placeholder)}>
            Initializing list…
          </div>
        ))}

      {!showingStartupView && selectedScope.id === TRASH.id && (
        <EmptyTrashButton readOnly={readOnly} onDeleted={clearDeletedArticle} />
      )}

      <div>
        <Collapse in={!showingStartupView && loading}>
          <LinearProgress
            variant="indeterminate"
            color={loadingFeeds ? "warning" : "primary"}
          />
        </Collapse>
      </div>

      {!showingStartupView && folderUnavailable && (
        <div className={cx(css.List, css.Placeholder)}>
          <Alert severity="info" data-testid="smart-folder-error">
            Edit this Smart Folder’s criteria to use it again.
            <ul>
              {missing?.topicIds.map((id) => (
                <li key={id} data-testid="missing-topic">
                  Topic criterion: unavailable Topic ({id})
                </li>
              ))}
              {missing?.tagIds.map((id) => (
                <li key={id} data-testid="missing-tag">
                  Tag criterion: unavailable Tag ({id})
                </li>
              ))}
            </ul>
          </Alert>
        </div>
      )}

      {data.restoredScopeMissing && (
        <div role="status" className={cx(css.List, css.Placeholder)}>
          This collection is unavailable.
        </div>
      )}

      {!showingStartupView &&
        !data.restoredScopeMissing &&
        !folderUnavailable &&
        !loading &&
        entities.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            <Typography component="div" variant="body2" color="text.disabled">
              {selectedScope.id === TRASH.id
                ? "Trash is empty"
                : getEmptyMessage(
                    articleScopeId ? "all" : (filter ?? "unread"),
                    ""
                  )}
            </Typography>
          </div>
        )}

      {!showingStartupView &&
        !folderUnavailable &&
        entities.length > 0 &&
        displayEntities.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            <Typography component="div" variant="body2" color="text.disabled">
              {getEmptyMessage(
                articleScopeId ? "all" : (filter ?? "unread"),
                filterText
              )}
            </Typography>
          </div>
        )}

      {!showingStartupView &&
        historyPeriod &&
        (nextHistoryPage || !onFirstHistoryPage) && (
          <div>
            {!onFirstHistoryPage && (
              <Button
                size="small"
                onClick={() => void goToFirstHistoryPage()}
                disabled={loading}
              >
                First page
              </Button>
            )}
            {nextHistoryPage && (
              <Button
                size="small"
                onClick={() => void goToNextHistoryPage()}
                disabled={loading}
              >
                Next page
              </Button>
            )}
          </div>
        )}

      {!showingStartupView &&
        !folderUnavailable &&
        displayEntities.length > 0 && (
          <Virtuoso
            data-testid="entity-list-scroller"
            ref={virtuosoRef}
            className={css.List}
            data={displayEntities}
            {...(liveAnchor
              ? {
                  initialTopMostItemIndex: Math.max(
                    0,
                    displayEntities.findIndex(({ id }) => id === liveAnchor)
                  ),
                }
              : {})}
            rangeChanged={handleLiveRange}
            itemContent={(_index, entity) => (
              <EntityListRow
                entity={entity}
                inTrash={
                  trashState[
                    isPartialAnnotation(entity) ? entity.reference : entity.id
                  ] ?? selectedScope.id === TRASH.id
                }
                selected={selectedEntityId === entity.id}
                rowRef={(node) => {
                  if (node) itemRefs.current.set(entity.id, node);
                  else itemRefs.current.delete(entity.id);
                }}
                tabIndex={
                  selectedEntityId === entity.id ||
                  (!displayEntities.some(
                    (value) => value.id === selectedEntityId
                  ) &&
                    displayEntities[0].id === entity.id)
                    ? 0
                    : -1
                }
                onKeyDown={handleEntityKeyDown}
                onClick={() =>
                  historyPeriod
                    ? selectEntity(entity, state.feedId, true)
                    : selectEntity(entity, state.feedId)
                }
              />
            )}
          />
        )}

      {!showingStartupView && loading && entities.length === 0 && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography component="div" variant="body2" color="text.disabled">
            Loading...
          </Typography>
        </div>
      )}

      {!showingStartupView && !articleScopeId && (
        <div className={css.Toolbar}>
          <Tooltip
            title={readOnly ? "This library is read-only" : "Mark all read"}
          >
            <span>
              <Button
                data-testid="mark-all-read"
                disabled={readOnly || selectedScope.id === TRASH.id}
                onClick={handleMarkEntriesRead}
              >
                Mark all read
              </Button>
            </span>
          </Tooltip>
        </div>
      )}
    </div>
  );
}
