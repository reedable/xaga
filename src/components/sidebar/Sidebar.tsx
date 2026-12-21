import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import type { StartupListStatus } from "../list/EntityList";
import SidebarFilterControl from "./SidebarFilterControl";
import SidebarFilterPanel from "./SidebarFilterPanel";
import { NameHighlightContext } from "./NameHighlightContext";
import { DeleteOutlined, Newspaper, Refresh } from "@mui/icons-material";
import {
  ButtonBase,
  IconButton,
  List,
  MenuItem,
  TextField,
  Tooltip,
} from "@mui/material";
import {
  useCallback,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { ALL_ENTITIES, TRASH } from "../../Shortcuts";
import { useAllEntitiesCounts } from "../../hooks/useAllEntitiesCounts";
import useRouter from "../../hooks/useRouter";
import SidebarEntity from "./SidebarEntity";
import CollectionCount, { ArticleCount } from "./CollectionCount";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useTagCounts } from "../../providers/TagCountsContext";
import {
  useLibraryMatches,
  useMatchCounted,
} from "../../providers/LibraryMatchesContext";
import {
  findCounts,
  matchesCount,
  type Counted,
} from "../../utils/collectionCounts";
import useAbortController from "../../hooks/useAbortController";
import { useFeeds } from "../../hooks/useFeeds";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useSidebar } from "../../hooks/useSidebar";
import { useTopics } from "../../hooks/useTopics";
import { useSites } from "../../hooks/useSites";
import { useShortcutTargets } from "../../hooks/useShortcutTargets";
import cx from "../../utils/cx";
import FeedList from "./FeedList";
import ShortcutList from "./ShortcutList";
import css from "./Sidebar.module.css";
import TopicList from "./TopicList";
import TagList from "./TagList";
import { useTags } from "../../providers/TagsContext";
import SiteList from "./SiteList";
import type { Feed, Site, Topic } from "../../types";
import HistoryList from "./HistoryList";
import { SidebarListLayoutContext } from "./SidebarListLayoutContext";
import type { ListType } from "../../providers/ExpandedListContext";

type SidebarProps = {
  className?: string;
  historyYears?: number[];
  nameFilter: string;
  onNameFilterChange: (text: string) => void;
  filterPanelOpen: boolean;
  onFilterPanelOpenChange: (open: boolean) => void;
  onAddFeed: () => void;
  onAddTopic: () => void;
  onEditFeed: (feed: Feed) => void;
  onEditTopic: (topic: Topic) => void;
  onEditSite: (site: Site) => void;
  startupListStatus?: StartupListStatus;
  libraryBadgeRef?: (element: HTMLSpanElement | null) => void;
};

export function Sidebar({
  className,
  historyYears,
  nameFilter,
  onNameFilterChange,
  filterPanelOpen,
  onFilterPanelOpenChange,
  onAddFeed,
  onAddTopic,
  onEditFeed,
  onEditTopic,
  onEditSite,
  libraryBadgeRef,
  startupListStatus,
}: SidebarProps) {
  const filterTriggerRef = useRef<HTMLButtonElement>(null);
  const filterInputRef = useRef<HTMLInputElement>(null);
  // Only the button moves focus into the panel; a restored panel does not.
  const focusFilterInput = useRef(false);
  const filterPanelId = useId();
  const listsRef = useRef<HTMLDivElement>(null);
  const [compact, setCompact] = useState(false);
  const [actions, setActions] = useState<HTMLSpanElement | null>(null);
  const [listOptions, setListOptions] = useState<
    { value: ListType; label: string }[]
  >([]);
  const compactRef = useRef(false);
  const transferFocus = useRef(false);
  const [, abortControllerRef] = useAbortController();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const isLibraryReadOnly = useLibraryReadOnly();

  const { tags } = useTags();
  const {
    targets: pinnedTargets,
    missing: missingPins,
    hierarchy,
  } = useShortcutTargets();
  const { topics } = useTopics(abortControllerRef);

  const { loading, loadingFeedIds, feeds, refreshAllFeeds } =
    useFeeds(abortControllerRef);
  const { selectShortcutTarget, state } = useRouter();
  const counts = useAllEntitiesCounts();
  const matches = useLibraryMatches();
  const allEntities = useMemo(
    () => ({ ...ALL_ENTITIES, ...counts, matchCount: matches?.all }),
    [counts, matches]
  );

  const { expandedList, setExpandedList } = useSidebar(abortControllerRef);
  const { sites } = useSites(abortControllerRef);
  const { countKind } = useCollectionFilter();
  const tagCounts = useTagCounts();
  const normalizedFilter = nameFilter.trim().toLocaleLowerCase();
  const matchesFilter = useCallback(
    (collection: Counted & { title: string }) =>
      collection.title.toLocaleLowerCase().includes(normalizedFilter) &&
      matchesCount(collection, countKind),
    [countKind, normalizedFilter]
  );
  const filtering = !!normalizedFilter || !!countKind;
  const totalWhileFiltering = (all: unknown[]) =>
    filtering ? all.length : undefined;

  useLayoutEffect(() => {
    if (!filterPanelOpen || !focusFilterInput.current) return;
    focusFilterInput.current = false;
    filterInputRef.current?.focus();
  }, [filterPanelOpen]);

  const countedTopics = useMatchCounted(topics, "topics");
  const countedFeeds = useMatchCounted(feeds, "feeds");
  const countedSites = useMatchCounted(sites, "sites");
  const countedTags = useMatchCounted(tags, "tags");
  const filteredTopics = useMemo(
    () => countedTopics.filter(matchesFilter),
    [matchesFilter, countedTopics]
  );
  const filteredFeeds = useMemo(
    () => countedFeeds.filter(matchesFilter),
    [countedFeeds, matchesFilter]
  );
  const filteredSites = useMemo(
    () => countedSites.filter(matchesFilter),
    [matchesFilter, countedSites]
  );

  const filteredTags = useMemo(
    () =>
      countedTags.filter((tag) =>
        matchesFilter({
          title: tag.name,
          matchCount: tag.matchCount,
          ...findCounts(tagCounts, tag.id),
        })
      ),
    [matchesFilter, countedTags, tagCounts]
  );

  const historyEnabled = historyYears !== undefined;
  const defaultList = indexing ? "SHORTCUTS" : "FEEDS";
  const availableList =
    expandedList === "HISTORY"
      ? historyEnabled
        ? expandedList
        : null
      : indexing || expandedList === "FEEDS"
        ? expandedList
        : null;
  const selectedList =
    !indexing && !historyEnabled
      ? "FEEDS"
      : compact
        ? (availableList ?? defaultList)
        : availableList;

  useLayoutEffect(() => {
    const region = listsRef.current;
    if (!region || typeof ResizeObserver === "undefined") return;
    const headers = [
      ...region.querySelectorAll<HTMLElement>("[data-sidebar-section-header]"),
    ];
    setListOptions(
      headers.map((header) => ({
        value: header.dataset.sidebarSectionHeader!.toUpperCase() as ListType,
        label: header.dataset.sectionLabel!,
      }))
    );
    const update = () => {
      const total = headers.reduce(
        (sum, header) => sum + header.getBoundingClientRect().height,
        0
      );
      const next =
        total > 0 && region.getBoundingClientRect().height < 2 * total;
      if (compactRef.current !== next) {
        const focused = document.activeElement;
        transferFocus.current =
          headers.some((header) => header.contains(focused)) ||
          !!focused?.closest("[data-sidebar-compact-header]");
        compactRef.current = next;
        setCompact(next);
      }
    };
    const observer = new ResizeObserver(update);
    observer.observe(region);
    headers.forEach((header) => observer.observe(header));
    update();
    return () => observer.disconnect();
  }, [indexing, historyEnabled]);

  useLayoutEffect(() => {
    if (!transferFocus.current) return;
    transferFocus.current = false;
    const target = compact
      ? listsRef.current?.querySelector<HTMLElement>(
          '[data-testid="sidebar-list-selector"] [role="combobox"]'
        )
      : listsRef.current?.querySelector<HTMLElement>(
          `[data-testid="sidebar-${(expandedList ?? "SHORTCUTS").toLowerCase()}-toggle"]`
        );
    target?.focus();
  }, [compact, expandedList]);

  const listSelector = (
    <TextField
      className={css.ListSelector}
      select
      size="small"
      aria-label="Collection list"
      data-testid="sidebar-list-selector"
      value={selectedList ?? defaultList}
      onChange={(event) => setExpandedList(event.target.value as ListType)}
      slotProps={{ select: { MenuProps: { transitionDuration: 0 } } }}
      variant="standard"
    >
      {listOptions.map(({ value, label }) => (
        <MenuItem key={value} value={value} className={css.ListOption}>
          {label}
        </MenuItem>
      ))}
    </TextField>
  );

  const handleExpandedList = useCallback(
    (listType: typeof expandedList) => {
      setExpandedList((prev) => (prev === listType ? null : listType));
    },
    [setExpandedList]
  );

  const [spin, setSpin] = useState(false);

  const handleRefreshAllFeeds = async () => {
    if (spin || loading) return;
    setSpin(true);
    try {
      await refreshAllFeeds();
    } finally {
      setSpin(false);
    }
  };

  return (
    <div className={cx(className, css.Sidebar)}>
      <div className={css.Buttons} data-library-toolbar>
        {isLibraryReadOnly ? (
          <span
            key="library-options"
            className={css.LibraryBadgeSlot}
            ref={libraryBadgeRef}
          />
        ) : startupListStatus?.kind === "checking" ? (
          <span key="initializing" role="status" className={css.StartupBadge}>
            Updating…
          </span>
        ) : startupListStatus?.kind === "update" ? (
          <ButtonBase
            key="update"
            className={cx(
              css.StartupBadge,
              css.StartupUpdate,
              css.ToolbarButton
            )}
            aria-label="Show updated list"
            onClick={startupListStatus.apply}
          >
            Update
          </ButtonBase>
        ) : null}
        <SidebarFilterControl
          ref={filterTriggerRef}
          className={css.ToolbarButton}
          nameFilter={nameFilter}
          open={filterPanelOpen}
          panelId={filterPanelId}
          onToggle={() => {
            focusFilterInput.current = !filterPanelOpen;
            onFilterPanelOpenChange(!filterPanelOpen);
          }}
        />
        <Tooltip
          title={
            isLibraryReadOnly
              ? "This library is read-only"
              : spin || loading
                ? "Refresh in progress…"
                : "Refresh"
          }
        >
          {/* span keeps the Tooltip working when the button is disabled */}
          <span className={css.RefreshWrap}>
            <IconButton
              data-testid="refresh"
              className={cx(css.ToolbarButton, spin && css.Loading)}
              size="small"
              aria-label="Refresh"
              disabled={isLibraryReadOnly || spin || loading}
              onClick={() => handleRefreshAllFeeds()}
            >
              <Refresh fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
      </div>

      {filterPanelOpen && (
        <SidebarFilterPanel
          id={filterPanelId}
          inputRef={filterInputRef}
          nameFilter={nameFilter}
          onNameFilterChange={onNameFilterChange}
          onDismiss={() => {
            onFilterPanelOpenChange(false);
            filterTriggerRef.current?.focus();
          }}
        />
      )}

      <List dense disablePadding className={css.AllItems}>
        <SidebarEntity
          testId="all-items"
          icon={Newspaper}
          collection={allEntities}
          loading={loadingFeedIds.size > 0}
          selected={
            !state.articleScopeId && state.shortcutId === ALL_ENTITIES.id
          }
          onSelectCollection={selectShortcutTarget}
          renderSecondaryAction={
            counts
              ? () =>
                  countKind ? (
                    <CollectionCount collection={allEntities} />
                  ) : (
                    <ArticleCount count={counts.entryCount} />
                  )
              : undefined
          }
        />
        <SidebarEntity
          testId="trash"
          icon={DeleteOutlined}
          collection={TRASH}
          selected={state.shortcutId === TRASH.id}
          onSelectCollection={selectShortcutTarget}
        />
      </List>

      <div ref={listsRef} className={css.Lists} data-testid="sidebar-lists">
        {compact && (
          <div className={css.CompactHeader} data-sidebar-compact-header>
            {listSelector}
            <span ref={setActions} className={css.CompactActions} />
          </div>
        )}

        <NameHighlightContext.Provider value={normalizedFilter}>
          <SidebarListLayoutContext.Provider value={{ compact, actions }}>
            {indexing && (
              <>
                <ShortcutList
                  shortcuts={pinnedTargets}
                  hierarchy={hierarchy}
                  filter={nameFilter}
                  missing={missingPins}
                  onEditFeed={onEditFeed}
                  onEditTopic={onEditTopic}
                  onEditSite={onEditSite}
                  onClickHeader={() => handleExpandedList("SHORTCUTS")}
                  isExpanded={selectedList === "SHORTCUTS"}
                />

                <TopicList
                  topics={filteredTopics}
                  total={totalWhileFiltering(topics)}
                  onEditTopic={onEditTopic}
                  addDisabled={isLibraryReadOnly}
                  onAddTopic={onAddTopic}
                  onClickHeader={() => handleExpandedList("TOPICS")}
                  isExpanded={selectedList === "TOPICS"}
                />
              </>
            )}
            <FeedList
              feeds={filteredFeeds}
              total={totalWhileFiltering(feeds)}
              onEditFeed={onEditFeed}
              addDisabled={isLibraryReadOnly}
              onAddFeed={onAddFeed}
              onClickHeader={() => handleExpandedList("FEEDS")}
              isExpanded={selectedList === "FEEDS"}
            />

            {historyYears && (
              <HistoryList
                years={historyYears}
                filter={normalizedFilter}
                expanded={selectedList === "HISTORY"}
                onToggle={() => handleExpandedList("HISTORY")}
              />
            )}

            {indexing && (
              <>
                <SiteList
                  sites={filteredSites}
                  total={totalWhileFiltering(sites)}
                  onEditSite={onEditSite}
                  onClickHeader={() => handleExpandedList("SITES")}
                  isExpanded={selectedList === "SITES"}
                />

                <TagList
                  tags={filteredTags}
                  total={totalWhileFiltering(tags)}
                  isExpanded={selectedList === "TAGS"}
                  onClickHeader={() => handleExpandedList("TAGS")}
                />
              </>
            )}
          </SidebarListLayoutContext.Provider>
        </NameHighlightContext.Provider>
      </div>
    </div>
  );
}
