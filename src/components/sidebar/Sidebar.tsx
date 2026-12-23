import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import type { StartupListStatus } from "../list/EntityList";
import SidebarAddControl, { type AddAction } from "./SidebarAddControl";
import SidebarFilterControl from "./SidebarFilterControl";
import SidebarFilterPanel from "./SidebarFilterPanel";
import SidebarToggle from "./SidebarToggle";
import { NameHighlightContext } from "./NameHighlightContext";
import { Refresh } from "@mui/icons-material";
import { AllItemsIcon, TrashIcon } from "../collectionIcons";
import { List, MenuItem } from "@mui/material";
import { Button } from "../controls/Button";
import { IconButton } from "../controls/IconButton";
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
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { useTagCounts } from "../../providers/TagCountsContext";
import {
  useLibraryMatches,
  useMatchCounted,
} from "../../providers/LibraryMatchesContext";
import {
  findCounts,
  matchesCount,
  nameMatches,
  normalizeNameText,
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
import Dropdown from "../Dropdown";
import { ToolbarCapsule } from "../ToolbarControls";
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
  const [createRequest, setCreateRequest] = useState(0);
  const [listOptions, setListOptions] = useState<
    { value: ListType; label: string }[]
  >([]);
  const compactRef = useRef(false);
  const transferFocus = useRef(false);
  const [, abortControllerRef] = useAbortController();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const isLibraryReadOnly = useLibraryReadOnly();
  const { setEditing: setEditingSmartFolder } = useSmartFolders();

  const { tags } = useTags();
  const {
    targets: pinnedTargets,
    missing: missingPins,
    hierarchy,
  } = useShortcutTargets();
  const { topics } = useTopics(abortControllerRef);

  const { loading, refreshing, feeds, refreshAllFeeds } =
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
  const { countKind, libraryFilter } = useCollectionFilter();
  const tagCounts = useTagCounts();
  // Names match the library filter's text only while the Sidebar filters.
  const nameText = countKind ? normalizeNameText(libraryFilter.text) : "";
  const matchesFilter = useCallback(
    (collection: Counted & { title: string }) =>
      matchesCount(collection, countKind) ||
      nameMatches(collection.title, nameText),
    [countKind, nameText]
  );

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
          title: tag.title,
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
    <Dropdown<ListType>
      large
      fullWidth
      aria-label="Collection list"
      data-testid="sidebar-list-selector"
      value={selectedList ?? defaultList}
      onChange={(event) => setExpandedList(event.target.value as ListType)}
      MenuProps={{ transitionDuration: 0 }}
    >
      {listOptions.map(({ value, label }) => (
        <MenuItem key={value} value={value} className={css.ListOption}>
          {label}
        </MenuItem>
      ))}
    </Dropdown>
  );

  const handleExpandedList = useCallback(
    (listType: typeof expandedList) => {
      setExpandedList((prev) => (prev === listType ? null : listType));
    },
    [setExpandedList]
  );

  const addFeed: AddAction[] = [
    { testId: "add-feed", label: "New Feed…", run: onAddFeed },
  ];
  const addTopic: AddAction[] = [
    { testId: "add-topic", label: "New Topic…", run: onAddTopic },
  ];
  const addFavorites: AddAction[] = [
    {
      testId: "create-folder",
      label: "New Folder…",
      run: () => {
        setCreateRequest((value) => value + 1);
        setExpandedList("SHORTCUTS");
      },
    },
    {
      testId: "create-smart-folder",
      label: "New Smart Folder…",
      run: () => {
        setEditingSmartFolder(null);
        setExpandedList("SHORTCUTS");
      },
    },
  ];

  const handleRefreshAllFeeds = async () => {
    if (refreshing || loading) return;
    await refreshAllFeeds();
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
          <Button
            key="update"
            size="small"
            className={cx(css.StartupUpdate, css.ToolbarButton)}
            aria-label="Show updated list"
            onClick={startupListStatus.apply}
          >
            Update
          </Button>
        ) : null}
        <ToolbarCapsule className={css.ButtonGroup}>
          <SidebarAddControl
            className={css.ToolbarButton}
            // Without the index there are only Feeds.
            actions={
              indexing ? [...addFeed, ...addTopic, ...addFavorites] : addFeed
            }
          />

          <span
            title={
              isLibraryReadOnly
                ? "This library is read-only"
                : refreshing || loading
                  ? "Refresh in progress…"
                  : "Refresh library"
            }
            className={css.RefreshWrap}
          >
            <IconButton
              data-testid="refresh"
              className={cx(css.ToolbarButton, refreshing && css.Loading)}
              size="large"
              aria-label="Refresh library"
              disabled={isLibraryReadOnly || refreshing || loading}
              onClick={() => handleRefreshAllFeeds()}
            >
              <Refresh fontSize="small" />
            </IconButton>
          </span>

          <SidebarFilterControl
            ref={filterTriggerRef}
            className={css.ToolbarButton}
            open={filterPanelOpen}
            panelId={filterPanelId}
            onToggle={() => {
              focusFilterInput.current = !filterPanelOpen;
              onFilterPanelOpenChange(!filterPanelOpen);
            }}
          />

          <SidebarToggle className={css.ToolbarButton} />
        </ToolbarCapsule>
      </div>

      {filterPanelOpen && (
        <SidebarFilterPanel
          id={filterPanelId}
          inputRef={filterInputRef}
          onDismiss={() => {
            onFilterPanelOpenChange(false);
            filterTriggerRef.current?.focus();
          }}
        />
      )}

      <List dense disablePadding className={css.AllItems}>
        <SidebarEntity
          testId="all-items"
          icon={AllItemsIcon}
          collection={allEntities}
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
          icon={TrashIcon}
          collection={TRASH}
          selected={state.shortcutId === TRASH.id}
          onSelectCollection={selectShortcutTarget}
        />
      </List>

      <div ref={listsRef} className={css.Lists} data-testid="sidebar-lists">
        {compact && (
          <div className={css.CompactHeader} data-sidebar-compact-header>
            {listSelector}
          </div>
        )}

        <NameHighlightContext.Provider value={nameText}>
          <SidebarListLayoutContext.Provider value={{ compact }}>
            {indexing && (
              <>
                <ShortcutList
                  shortcuts={pinnedTargets}
                  hierarchy={hierarchy}
                  filter={nameText}
                  missing={missingPins}
                  onEditFeed={onEditFeed}
                  onEditTopic={onEditTopic}
                  onEditSite={onEditSite}
                  onClickHeader={() => handleExpandedList("SHORTCUTS")}
                  addActions={addFavorites}
                  isExpanded={selectedList === "SHORTCUTS"}
                  createRequest={createRequest}
                />

                <TopicList
                  topics={filteredTopics}
                  onEditTopic={onEditTopic}
                  onClickHeader={() => handleExpandedList("TOPICS")}
                  addActions={addTopic}
                  isExpanded={selectedList === "TOPICS"}
                />
              </>
            )}
            <FeedList
              feeds={filteredFeeds}
              onEditFeed={onEditFeed}
              onClickHeader={() => handleExpandedList("FEEDS")}
              addActions={addFeed}
              isExpanded={selectedList === "FEEDS"}
            />

            {indexing && (
              <>
                <SiteList
                  sites={filteredSites}
                  onEditSite={onEditSite}
                  onClickHeader={() => handleExpandedList("SITES")}
                  isExpanded={selectedList === "SITES"}
                />

                <TagList
                  tags={filteredTags}
                  isExpanded={selectedList === "TAGS"}
                  onClickHeader={() => handleExpandedList("TAGS")}
                />
              </>
            )}

            {historyYears && (
              <HistoryList
                years={historyYears}
                filter={nameText}
                expanded={selectedList === "HISTORY"}
                onToggle={() => handleExpandedList("HISTORY")}
              />
            )}
          </SidebarListLayoutContext.Provider>
        </NameHighlightContext.Provider>
      </div>
    </div>
  );
}
