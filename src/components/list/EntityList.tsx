import type { CollectionFilter } from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { onArticleMoved, onTrashEmptied } from "../../events/trash";
import { RestoredList, type RestoredListHandle } from "./RestoredList";
import { matchesStartupViewport } from "./startupViewSnapshot";
import type { StartupView } from "./useRestoreStartupView";
import { useEntityListData } from "./useEntityListData";
import { useStartupViewSnapshot } from "./useStartupViewSnapshot";
import { ClearImportedButton } from "./ClearImportedButton";
import { EmptyTrashButton } from "./EmptyTrashButton";
import { EntityListHeader } from "./EntityListHeader";
import { FirstRowSpace } from "./FirstRowSpace";
import { EditTagDialogs } from "../EditTagDialogs";
import EditHistoryDialog from "../dialogs/EditHistoryDialog";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { ArticleContextMenu } from "./ArticleContextMenu";
import { EntityListRow } from "./EntityListRow";
import { useRowContextMenu } from "../sidebar/useRowContextMenu";
import type { AddActions } from "../sidebar/SidebarAddControl";
import { useLocalDay } from "../../hooks/useLocalDay";
import { DateGroupContextMenu } from "./DateGroupContextMenu";
import { DateHeading } from "./DateHeading";
import { groupByLocalDay, groupByListedDay, isDateOrdered } from "./dateGroups";
import { getEntityDate } from "../../utils/formatDate";
import { useReadingPane } from "../../providers/ReadingPaneContext";
import { favoriteKey } from "../../favorites";
import { favoriteReference } from "../../utils/projectFavoriteTree";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import {
  Collapse,
  LinearProgress,
  Typography,
  type SelectChangeEvent,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";
import { useLibraryMatchesError } from "../../providers/LibraryMatchesContext";
import { Button } from "../controls/Button";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  GroupedVirtuoso,
  Virtuoso,
  type ListRange,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useLocation, useNavigationType } from "react-router-dom";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import useRouter from "../../hooks/useRouter";
import { IMPORTED, TRASH } from "../../collections";
import {
  isEntry,
  isFeed,
  isManagedCollection,
  isPartialAnnotation,
  isSite,
  isTopic,
  type Entry,
  type Feed,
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

function getEmptyMessage(filter: CollectionFilter): string {
  return filter === "all" ? "No items" : `No ${filter} items`;
}

export type StartupListStatus =
  | { kind: "checking" }
  | { kind: "update"; apply: () => void };

/** Keeps the browser's own menu from opening where Xaga offers none. */
const noContextMenu = {
  onContextMenu: (event: React.MouseEvent) => event.preventDefault(),
};

const checkingStartupList: StartupListStatus = { kind: "checking" };

type EntityListProps = {
  startupView?: StartupView;
  newFeed?: NewFeedList;
  onStartupStatusChange?: (update?: StartupListStatus) => void;
  filter: CollectionFilter;
  /** Saved with the startup view; the Sidebar renders the panel. */
  className?: string;
  isSelectableHeader: boolean;
  addActions: AddActions;
  onEditFeed: (feed: Feed) => void;
  onEditTopic: (topic: Topic) => void;
  onEditSite?: (site: Site) => void;
};

export function EntityList({
  startupView,
  newFeed,
  onStartupStatusChange,
  filter,
  className,
  isSelectableHeader,
  addActions,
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
    selectFavorite,
    replaceAnnotationSelection,
    state,
    selectTags,
    leaveCollection,
  } = useRouter();
  const smartFolders = useSmartFolders();
  const [headerOpen, setHeaderOpen] = useState(false);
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
    filter,
    readOnly,
    replaceAnnotationSelection,
  });
  // Removing the open article from Favorites keeps its list, so look for it there
  // only when the user opens or returns to it. `undefined` is not a return.
  const returnKey =
    navigationType === "POP"
      ? location.key
      : state.localHistoryReplay && state.openingRevision;
  const kept = useRef<{ articleId: string; returnKey: unknown }>(undefined);
  const { scopeMissing, listedArticleId, favoriteId } = data;
  useEffect(() => {
    if (listedArticleId && favoriteId)
      kept.current = { articleId: listedArticleId, returnKey };
    else if (
      !listedArticleId ||
      kept.current?.articleId !== listedArticleId ||
      (returnKey !== undefined && kept.current.returnKey !== returnKey)
    ) {
      kept.current = undefined;
      if (scopeMissing) leaveCollection();
    }
  }, [scopeMissing, listedArticleId, favoriteId, returnKey, leaveCollection]);
  const { libraryFilter } = useCollectionFilter();
  const matchesError = useLibraryMatchesError();
  const [dismissedStartupView, dismissStartupView] = useState(false);
  const [comparison, setComparison] = useState<{
    kind: "match" | "different";
    fresh: NonNullable<typeof data.snapshotResult>;
  }>();
  const [liveAnchor, setLiveAnchor] = useState<{
    id: string;
    offset?: number;
  }>();
  const restoredList = useRef<RestoredListHandle>(null);
  const [restoredScrolling, setRestoredScrolling] = useState(false);
  /** The row that takes back the focus it had in the restored list. */
  const focusOnMount = useRef<string>(undefined);
  /** The focusable node of each rendered row, by entity ID. */
  const itemRefs = useRef(new Map<string, HTMLDivElement>());
  const restoredAnchor = useRef<string | undefined>(undefined);
  const startupContextApplied =
    startupView && startupView === data.appliedStartupView;
  const startupFiltersMatch =
    startupView &&
    (!startupView.filter || filter === startupView.filter) &&
    (!startupView.libraryFilter ||
      JSON.stringify(libraryFilter) ===
        JSON.stringify(startupView.libraryFilter)) &&
    // Startup keeps Topics on Most recent until the user changes the sort.
    (!startupView.topicSort || data.topicSort === "timestamp");

  if (!dismissedStartupView && startupContextApplied && !startupFiltersMatch)
    dismissStartupView(true);
  const restoredView =
    !dismissedStartupView && startupFiltersMatch && startupContextApplied
      ? startupView
      : undefined;
  const { applyStartupResult, snapshotResult: fresh } = data;
  if (restoredView && fresh?.entities && !data.libraryPending && !comparison) {
    setComparison({
      kind: matchesStartupViewport(
        restoredView,
        data.filterByLibrary(fresh.entities)
      )
        ? "match"
        : "different",
      fresh,
    });
  } else if (comparison && !restoredView) {
    setComparison(undefined);
  }

  const [initializingAtMount] = useState(data.initializing);
  const startupPending = restoredView
    ? !comparison && (!data.liveRequestSettled || data.loading)
    : initializingAtMount && !data.liveRequestSettled;
  const showingStartupView = !!restoredView || startupPending;

  const applyUpdate = useCallback(() => {
    if (
      !restoredView ||
      comparison?.kind !== "different" ||
      !applyStartupResult(comparison.fresh)
    )
      return;
    const anchor = restoredAnchor.current ?? restoredView.anchor;
    setLiveAnchor(anchor ? { id: anchor } : undefined);
    dismissStartupView(true);
    if (
      document.activeElement?.getAttribute("aria-label") === "Show updated list"
    )
      headerRef.current?.focus({ preventScroll: true });
  }, [applyStartupResult, comparison, restoredView]);
  // A list that did not change becomes the live list in place, without a notice.
  // Replacing it during a scroll would stop the scroll.
  useEffect(() => {
    if (!restoredView || comparison?.kind !== "match" || restoredScrolling)
      return;
    const frame = requestAnimationFrame(() => {
      const position = restoredList.current?.position();
      if (!applyStartupResult(comparison.fresh)) return;
      focusOnMount.current = position?.focusedId;
      setLiveAnchor(
        position?.id ? { id: position.id, offset: position.offset } : undefined
      );
      dismissStartupView(true);
    });
    return () => cancelAnimationFrame(frame);
  }, [applyStartupResult, comparison, restoredScrolling, restoredView]);
  const hasStartupUpdate = !!restoredView && comparison?.kind === "different";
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
  const handleRestoredRange = useCallback(
    (range: ListRange) => {
      restoredAnchor.current = restoredView?.rows[range.startIndex]?.id;
    },
    [restoredView]
  );
  // Virtuoso hides the rows until it has scrolled to the first one, and a hidden row
  // cannot take focus. Focus that has moved elsewhere stays there.
  useEffect(() => {
    if (!dismissedStartupView || !focusOnMount.current) return;
    const id = focusOnMount.current;
    focusOnMount.current = undefined;
    let attempts = 30;
    let frame = 0;
    const focus = () => {
      if (document.activeElement !== document.body) return;
      itemRefs.current.get(id)?.focus({ preventScroll: true });
      if (--attempts) frame = requestAnimationFrame(focus);
    };
    frame = requestAnimationFrame(focus);
    return () => cancelAnimationFrame(frame);
  }, [dismissedStartupView]);
  const {
    tagIds,
    tags,
    resolvedFavorites,
    smartFolder,
    folderUnavailable,
    missing,
    loading,
    selectedScope,
    entities,
    displayEntities,
    listLoading,
    handleMarkEntriesRead,
    markEntriesRead,
    markListedEntriesRead,
    leavingIds,
    rowAfterRemoval,
    markEntryUnread,
    historyPeriod,
    findVisitedAt,
    findImportedAt,
    findVisitView,
  } = data;
  // The Feed whose reading preference applies to an article opened from this list.
  const openingFeedId = isFeed(selectedScope) ? selectedScope.id : undefined;

  // Virtuoso only renders on-screen rows, so moving the selection off-screen
  // requires an imperative scroll to bring the target row into view before it
  // can receive DOM focus.
  const virtuosoRef = useRef<VirtuosoHandle>(null);

  const { setEditing } = smartFolders;
  const indexing = useEmbeddingStartupState() !== "disabled";
  const [editingCollection, setEditingCollection] = useState<
    "tag" | "history"
  >();
  // A selection of several Tags has no single Tag to edit.
  const editedTag =
    indexing && tagIds?.length === 1
      ? tags.find((tag) => tag.id === tagIds[0])
      : undefined;
  // The label is the heading of the dialog that the action opens, with "…".
  const edit = useMemo(() => {
    if (smartFolder)
      return {
        // A read-only Smart Folder offers only its criteria.
        label: readOnly ? "View criteria…" : "Edit Smart Folder…",
        run: () => setEditing(smartFolder),
      };
    if (editedTag)
      return { label: "Edit Tag…", run: () => setEditingCollection("tag") };
    if (indexing && historyPeriod)
      return {
        label: "History Settings…",
        run: () => setEditingCollection("history"),
      };
    if (isSite(selectedScope))
      return {
        label: "Site Settings…",
        run: () => onEditSite?.(selectedScope),
      };
    if (!isManagedCollection(selectedScope)) return undefined;
    if (isFeed(selectedScope))
      return { label: "Edit Feed…", run: () => onEditFeed(selectedScope) };
    if (isTopic(selectedScope))
      return { label: "Edit Topic…", run: () => onEditTopic(selectedScope) };
    return undefined;
  }, [
    smartFolder,
    readOnly,
    setEditing,
    editedTag,
    indexing,
    historyPeriod,
    selectedScope,
    onEditFeed,
    onEditTopic,
    onEditSite,
  ]);

  const openFavorite = resolvedFavorites.find(
    (target) =>
      target.id === favoriteId && isEntry(target) === !!listedArticleId
  );
  const headerValues = openFavorite
    ? [`favorite:${favoriteKey(favoriteReference(openFavorite))}`]
    : listedArticleId
      ? [`article:${listedArticleId}`]
      : tagIds
        ? tagIds.length
          ? tagIds.map((id) => `tag:${id}`)
          : ["tags:all"]
        : data.scopeReady
          ? [selectedScope.id]
          : [];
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
    if (id.startsWith("favorite:")) {
      const target = resolvedFavorites.find(
        (target) => `favorite:${favoriteKey(favoriteReference(target))}` === id
      );
      if (target) selectFavorite(target);
      return;
    }
    if (!id.startsWith("article:")) selectCollection({ id });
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

  // Removing rows moves the ones below them, which could leave the user's place
  // out of view and without focus. Virtuoso renders the shorter list first.
  const handledRemoval = useRef(rowAfterRemoval);
  useEffect(() => {
    if (!rowAfterRemoval || handledRemoval.current === rowAfterRemoval) return;
    handledRemoval.current = rowAfterRemoval;
    const { id } = rowAfterRemoval;
    const index = displayEntities.findIndex((entity) => entity.id === id);
    requestAnimationFrame(() => {
      const focused = document.activeElement;
      const takesFocus =
        focused === document.body ||
        [...itemRefs.current.values()].some((row) => row === focused);
      if (id === undefined || index < 0) {
        if (takesFocus) headerRef.current?.focus({ preventScroll: true });
        return;
      }
      virtuosoRef.current?.scrollIntoView({
        index,
        behavior: "auto",
        done: () => {
          if (takesFocus) itemRefs.current.get(id)?.focus();
        },
      });
    });
  }, [rowAfterRemoval, displayEntities]);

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
      if (historyPeriod)
        selectEntity(next, openingFeedId, true, findVisitView(next.id));
      else selectEntity(next, openingFeedId);
      virtuosoRef.current?.scrollIntoView({
        index: nextIndex,
        behavior: "auto",
        done: () => itemRefs.current.get(next.id)?.focus(),
      });
    },
    [displayEntities, selectEntity, openingFeedId, historyPeriod, findVisitView]
  );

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

  const today = useLocalDay();
  const dateGroups = useMemo(() => {
    if (historyPeriod)
      return groupByListedDay(
        displayEntities,
        ({ id }) => findVisitedAt(id),
        today
      );
    if (selectedScope.id === IMPORTED.id)
      return groupByListedDay(
        displayEntities,
        ({ id }) => findImportedAt(id),
        today
      );
    return isDateOrdered({
      article: !!listedArticleId,
      trash: selectedScope.id === TRASH.id,
      topic: isTopic(selectedScope),
      topicSort: data.topicSort,
    })
      ? groupByLocalDay(displayEntities, getEntityDate, today)
      : undefined;
  }, [
    today,
    findVisitedAt,
    findImportedAt,
    historyPeriod,
    listedArticleId,
    selectedScope,
    data.topicSort,
    displayEntities,
  ]);
  const emptyMessage =
    selectedScope.id === TRASH.id
      ? "Trash is empty"
      : selectedScope.id === IMPORTED.id && filter === "all"
        ? "No imported articles"
        : getEmptyMessage(listedArticleId ? "all" : filter);
  const liveAnchorProps = liveAnchor
    ? {
        initialTopMostItemIndex: {
          index: Math.max(
            0,
            displayEntities.findIndex(({ id }) => id === liveAnchor.id)
          ),
          align: "start" as const,
          offset: liveAnchor.offset,
        },
      }
    : {};
  const isInTrash = (entity: (typeof displayEntities)[number]) =>
    trashState[isPartialAnnotation(entity) ? entity.reference : entity.id] ??
    (selectedScope.id === TRASH.id || (isEntry(entity) && !!entity.isTrashed));

  const articleMenu = useRowContextMenu<Entry>();
  const menuEntry = articleMenu.latestValue;
  // The menu of a date heading opens for the first row below the heading.
  const dateMenu = useRowContextMenu<string>();
  const firstRowOfGroup = (index: number) =>
    displayEntities[
      dateGroups!.slice(0, index).reduce((sum, { count }) => sum + count, 0)
    ].id;
  /**
   * The unread articles above a row, and the row's own when `inclusive`.
   * Annotations have no read status, and an article in Trash cannot change.
   */
  const unreadAbove = (id: string | undefined, inclusive = false) => {
    const index = displayEntities.findIndex((entity) => entity.id === id);
    if (index < 0) return [];
    return displayEntities
      .slice(0, inclusive ? index + 1 : index)
      .filter(isEntry)
      .filter((entry) => entry.isUnread && !isInTrash(entry))
      .map((entry) => entry.id);
  };

  const renderRow = (entity: (typeof displayEntities)[number]) => (
    <EntityListRow
      entity={entity}
      inTrash={isInTrash(entity)}
      leaving={leavingIds.has(entity.id)}
      contextMenu={
        isEntry(entity) && !isInTrash(entity)
          ? articleMenu.bind(entity)
          : noContextMenu
      }
      selected={selectedEntityId === entity.id}
      rowRef={(node) => {
        if (node) {
          itemRefs.current.set(entity.id, node);
        } else itemRefs.current.delete(entity.id);
      }}
      tabIndex={
        selectedEntityId === entity.id ||
        (!displayEntities.some((value) => value.id === selectedEntityId) &&
          displayEntities[0].id === entity.id)
          ? 0
          : -1
      }
      onKeyDown={handleEntityKeyDown}
      onClick={() =>
        historyPeriod
          ? selectEntity(entity, openingFeedId, true, findVisitView(entity.id))
          : selectEntity(entity, openingFeedId)
      }
    />
  );

  return (
    <div className={cx(className, css.EntityList)}>
      <EntityListHeader
        data={data}
        headerRef={headerRef}
        readOnly={readOnly}
        isSelectableHeader={isSelectableHeader}
        addActions={addActions}
        edit={edit}
        headerOpen={headerOpen}
        setHeaderOpen={setHeaderOpen}
        headerValues={headerValues}
        handleCollectionChange={handleCollectionChange}
      />
      {editedTag && (
        <EditTagDialogs
          tag={editedTag}
          open={editingCollection === "tag"}
          onClose={() => setEditingCollection(undefined)}
          onExited={() =>
            headerRef.current
              ?.querySelector<HTMLElement>('[data-testid="edit-collection"]')
              ?.focus()
          }
        />
      )}
      {indexing && historyPeriod && (
        <EditHistoryDialog
          period={editingCollection === "history" ? historyPeriod : null}
          title={selectedScope.title}
          onClose={() => setEditingCollection(undefined)}
        />
      )}

      {showingStartupView &&
        (restoredView ? (
          <RestoredList
            ref={restoredList}
            snapshot={restoredView}
            emptyMessage={
              // A list that could not be checked is not known to be empty.
              startupPending || comparison ? emptyMessage : undefined
            }
            onScrolling={setRestoredScrolling}
            onRangeChanged={handleRestoredRange}
            retry={
              !startupPending && !comparison && !data.indexBlocked
                ? data.retryList
                : undefined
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
                openingFeedId,
                row.articleView
              )
            }
          />
        ) : (
          <div role="status" className={cx(css.List, css.Placeholder)}>
            Initializing list…
          </div>
        ))}

      <div>
        <Collapse in={!showingStartupView && loading}>
          <LinearProgress variant="indeterminate" />
        </Collapse>
      </div>

      {!startupPending && data.indexProblem && (
        <IndexNotice problem={data.indexProblem} />
      )}
      {!showingStartupView && data.readFailed && (
        <ReadErrorNotice subject="this list" onRetry={data.retryList} />
      )}
      {!showingStartupView && data.libraryPending && matchesError && (
        <ReadErrorNotice
          subject="the items that match the library filter"
          onRetry={matchesError.retry}
        />
      )}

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

      {!showingStartupView &&
        !folderUnavailable &&
        !loading &&
        entities.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            {/* A list that could not be read is not known to be empty. */}
            {!data.indexBlocked && !data.readFailed && (
              <Typography component="div" variant="body2" color="text.disabled">
                {emptyMessage}
              </Typography>
            )}
          </div>
        )}

      {!showingStartupView &&
        !folderUnavailable &&
        !data.libraryPending &&
        entities.length > 0 &&
        displayEntities.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            <Typography component="div" variant="body2" color="text.disabled">
              {getEmptyMessage(listedArticleId ? "all" : filter)}
            </Typography>
          </div>
        )}

      {!showingStartupView &&
        !folderUnavailable &&
        displayEntities.length > 0 &&
        (dateGroups ? (
          <GroupedVirtuoso
            key="grouped"
            data-testid="entity-list-scroller"
            ref={virtuosoRef}
            className={css.List}
            groupCounts={dateGroups.map(({ count }) => count)}
            groupContent={(index) => (
              <DateHeading
                label={dateGroups[index].label}
                contextMenu={
                  index > 0
                    ? dateMenu.bind(firstRowOfGroup(index))
                    : noContextMenu
                }
              />
            )}
            {...liveAnchorProps}
            rangeChanged={handleLiveRange}
            itemContent={(index) => renderRow(displayEntities[index])}
          />
        ) : (
          <Virtuoso
            key="flat"
            data-testid="entity-list-scroller"
            ref={virtuosoRef}
            className={css.List}
            data={displayEntities}
            components={{ Header: FirstRowSpace }}
            {...liveAnchorProps}
            rangeChanged={handleLiveRange}
            itemContent={(_index, entity) => renderRow(entity)}
          />
        ))}

      {!showingStartupView && loading && entities.length === 0 && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography component="div" variant="body2" color="text.disabled">
            Loading...
          </Typography>
        </div>
      )}

      <DateGroupContextMenu
        menu={dateMenu}
        unreadAbove={unreadAbove(dateMenu.latestValue)}
        onMarkRead={(ids) => void markEntriesRead(ids)}
      />
      {menuEntry && (
        <ArticleContextMenu
          entry={menuEntry}
          menu={articleMenu}
          unreadThroughEntry={unreadAbove(menuEntry.id, true)}
          onMarkRead={(ids) => void markListedEntriesRead(ids, menuEntry.id)}
          onMarkUnread={(id) => void markEntryUnread(id)}
        />
      )}

      {!showingStartupView && !listedArticleId && (
        <div data-testid="list-footer" className={css.Toolbar}>
          {selectedScope.id === TRASH.id ? (
            <EmptyTrashButton
              readOnly={readOnly}
              onDeleted={clearDeletedArticle}
            />
          ) : (
            /* The label says what the button does; the tooltip only explains why it is disabled. */
            <span title={readOnly ? "This library is read-only" : undefined}>
              <Button
                data-testid="mark-all-read"
                disabled={readOnly}
                onClick={handleMarkEntriesRead}
              >
                Mark All Read
              </Button>
            </span>
          )}
          {selectedScope.id === IMPORTED.id && (
            <ClearImportedButton
              readOnly={readOnly}
              listedIds={() => displayEntities.map(({ id }) => id)}
            />
          )}
        </div>
      )}
    </div>
  );
}
