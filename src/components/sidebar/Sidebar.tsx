import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import type { StartupListStatus } from "../list/EntityList";
import SidebarAddControl, { type AddActions } from "./SidebarAddControl";
import SidebarFilterPanel from "./SidebarFilterPanel";
import { SidebarProgress } from "./SidebarProgress";
import SidebarToggle from "./SidebarToggle";
import { NameHighlightContext } from "./NameHighlightContext";
import { AllItemsIcon, ImportedIcon, TrashIcon } from "../collectionIcons";
import { RefreshLibraryButton } from "../RefreshLibraryButton";
import { List, MenuItem } from "@mui/material";
import { Button } from "../controls/Button";
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ALL_ENTITIES, IMPORTED, TRASH } from "../../collections";
import { useAllEntitiesCounts } from "../../hooks/useAllEntitiesCounts";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import LibraryRowContextMenu from "./LibraryRowContextMenu";
import TrashRowContextMenu from "./TrashRowContextMenu";
import SidebarEntity from "./SidebarEntity";
import CollectionCount, { ArticleCount } from "./CollectionCount";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useHeldPlaces } from "../../hooks/useHeldPlaces";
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
import { useResolvedFavorites } from "../../hooks/useResolvedFavorites";
import cx from "../../utils/cx";
import Dropdown from "../Dropdown";
import { ToolbarButtonGroup } from "../ToolbarButtonGroup";
import FeedList from "./FeedList";
import FavoriteList from "./FavoriteList";
import css from "./Sidebar.module.css";
import progressCss from "./SidebarProgress.module.css";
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
  addActions: AddActions;
  onEditFeed: (feed: Feed) => void;
  onEditTopic: (topic: Topic) => void;
  onEditSite: (site: Site) => void;
  startupListStatus?: StartupListStatus;
  libraryBadgeRef?: (element: HTMLSpanElement | null) => void;
};

export function Sidebar({
  className,
  historyYears,
  addActions,
  onEditFeed,
  onEditTopic,
  onEditSite,
  libraryBadgeRef,
  startupListStatus,
}: SidebarProps) {
  const listsRef = useRef<HTMLDivElement>(null);
  const [compact, setCompact] = useState(false);
  const [listOptions, setListOptions] = useState<
    { value: ListType; label: string }[]
  >([]);
  const compactRef = useRef(false);
  const transferFocus = useRef(false);
  const [, abortControllerRef] = useAbortController();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const isLibraryReadOnly = useLibraryReadOnly();

  const { tags, hasLoaded: tagsLoaded } = useTags();
  const {
    targets: resolvedFavorites,
    missing: missingFavorites,
    hierarchy,
  } = useResolvedFavorites();
  const { topics, hasLoaded: topicsLoaded } = useTopics(abortControllerRef);

  const {
    loading,
    refreshing,
    feeds,
    hasLoaded: feedsLoaded,
    refreshAllFeeds,
  } = useFeeds(abortControllerRef);
  const { selectCollection } = useRouter();
  const { listedId } = useOpenCollection();
  const counts = useAllEntitiesCounts();
  const matches = useLibraryMatches();
  const { expandedList, setExpandedList } = useSidebar(abortControllerRef);
  const { sites, hasLoaded: sitesLoaded } = useSites(abortControllerRef);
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

  const countedTopics = useHeldPlaces(
    "topics",
    useMatchCounted(topics, "topics"),
    topicsLoaded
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
  const matchedTags = useMatchCounted(tags, "tags");
  const countedTags = useHeldPlaces(
    "tags",
    useMemo(
      () =>
        matchedTags.map((tag) => ({
          ...tag,
          ...findCounts(tagCounts, tag.id),
        })),
      [matchedTags, tagCounts]
    ),
    tagsLoaded
  );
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
    () => countedTags.filter(matchesFilter),
    [matchesFilter, countedTags]
  );

  const historyEnabled = historyYears !== undefined;
  const defaultList = indexing ? "FAVORITES" : "FEEDS";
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
          `[data-testid="sidebar-${(expandedList ?? "FAVORITES").toLowerCase()}-toggle"]`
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
        ) : null}
        <ToolbarButtonGroup className={css.ButtonGroup}>
          <SidebarAddControl
            className={css.ToolbarButton}
            actions={addActions}
          />

          <RefreshLibraryButton
            data-testid="refresh"
            refreshing={refreshing}
            readOnly={isLibraryReadOnly}
            disabled={refreshing || loading}
            onClick={() => void handleRefreshAllFeeds()}
          />

          <SidebarToggle className={css.ToolbarButton} />
        </ToolbarButtonGroup>
      </div>

      <SidebarFilterPanel />

      <List dense disablePadding className={css.AllItems}>
        <LibraryRowContextMenu
          collection={{ ...ALL_ENTITIES, ...counts, matchCount: matches?.all }}
        >
          <SidebarEntity
            component="div"
            testId="all-items"
            icon={AllItemsIcon}
            collection={ALL_ENTITIES}
            selected={listedId === ALL_ENTITIES.id}
            onSelectCollection={selectCollection}
            renderSecondaryAction={
              counts
                ? () =>
                    countKind ? (
                      <CollectionCount
                        collection={{ ...counts, matchCount: matches?.all }}
                      />
                    ) : (
                      <ArticleCount count={counts.entryCount} />
                    )
                : undefined
            }
          />
        </LibraryRowContextMenu>
        <LibraryRowContextMenu collection={IMPORTED}>
          <SidebarEntity
            component="div"
            testId="imported"
            icon={ImportedIcon}
            collection={IMPORTED}
            selected={listedId === IMPORTED.id}
            onSelectCollection={selectCollection}
          />
        </LibraryRowContextMenu>
        <TrashRowContextMenu>
          <SidebarEntity
            component="div"
            testId="trash"
            icon={TrashIcon}
            collection={TRASH}
            selected={listedId === TRASH.id}
            onSelectCollection={selectCollection}
          />
        </TrashRowContextMenu>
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
                <FavoriteList
                  favorites={resolvedFavorites}
                  hierarchy={hierarchy}
                  filter={nameText}
                  missing={missingFavorites}
                  onEditFeed={onEditFeed}
                  onEditTopic={onEditTopic}
                  onEditSite={onEditSite}
                  onClickHeader={() => handleExpandedList("FAVORITES")}
                  addActions={addActions.favorites}
                  isExpanded={selectedList === "FAVORITES"}
                />

                <TopicList
                  topics={filteredTopics}
                  onEditTopic={onEditTopic}
                  onClickHeader={() => handleExpandedList("TOPICS")}
                  addActions={addActions.topics}
                  isExpanded={selectedList === "TOPICS"}
                />
              </>
            )}
            <FeedList
              feeds={filteredFeeds}
              onEditFeed={onEditFeed}
              onClickHeader={() => handleExpandedList("FEEDS")}
              addActions={addActions.feeds}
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

      <SidebarProgress
        checkingList={
          !isLibraryReadOnly && startupListStatus?.kind === "checking"
        }
      />
      {!isLibraryReadOnly && startupListStatus?.kind === "update" && (
        <div className={progressCss.Progress}>
          <Button
            size="small"
            aria-label="Show updated list"
            onClick={startupListStatus.apply}
          >
            Show Updated List
          </Button>
        </div>
      )}
    </div>
  );
}
