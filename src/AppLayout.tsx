import { useEmbeddingStartupState } from "./hooks/useEmbeddingStartupState";
import { onDocumentConflict } from "./events/documentConflict";
import { CloseIcon } from "./components/icons/CloseIcon";
import { ReadingPaneContext } from "./providers/ReadingPaneContext";
import { useWindowDrag } from "./hooks/useWindowDrag";
import ExpandedListContext from "./providers/ExpandedListContext";
import cx from "./utils/cx";
import { isIos } from "./utils/isIos";
import { getLayoutWidth } from "./utils/layoutWidth";
import { Modal, Collapse } from "@mui/material";
import { IconButton } from "./components/controls/IconButton";
import {
  startTransition,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useStartupFeedRefresh } from "./hooks/useStartupFeedRefresh";
import css from "./AppLayout.module.css";
import { EntityView } from "./components/content/EntityView";
import { ClearWebsiteDataAlert } from "./components/dialogs/ClearWebsiteDataAlert";
import EditSiteDialog from "./components/dialogs/EditSiteDialog";
import EditFeedDialog from "./components/dialogs/EditFeedDialog";
import EditTopicDialog from "./components/dialogs/EditTopicDialog";
import { EntityList } from "./components/list/EntityList";
import { saveNewFeedList } from "./components/list/newFeedList";
import { useRestoreStartupView } from "./components/list/useRestoreStartupView";
import FolderDialog, {
  type FolderDraft,
} from "./components/dialogs/FolderDialog";
import SmartFolderDialog from "./components/dialogs/SmartFolderDialog";
import { useSmartFolders } from "./providers/SmartFoldersContext";
import type { AddActions } from "./components/sidebar/SidebarAddControl";
import { useHistoryNavigation } from "./providers/HistoryNavigationContext";
import { ColumnResizeHandle } from "./components/ColumnResizeHandle";
import { SearchPanel } from "./components/search/SearchPanel";
import { SearchResultList } from "./components/search/SearchResultList";
import { Sidebar } from "./components/sidebar/Sidebar";
import { TitleBar } from "./components/titlebar/TitleBar";
import FavoritesMenu from "./components/FavoritesMenu";
import HistoryNavigationMenu from "./components/HistoryNavigationMenu";
import { useErrorSink } from "./hooks/useErrorSink";
import useAbortController from "./hooks/useAbortController";
import { useAppearance } from "./hooks/useAppearance";
import { useFeeds } from "./hooks/useFeeds";
import { useLayoutMotion } from "./hooks/useLayoutMotion";
import useRouter from "./hooks/useRouter";
import { useSlideArticle } from "./hooks/useSlideArticle";
import { useSwipe } from "./hooks/useSwipe";
import { useTopics } from "./hooks/useTopics";
import { usePlatform } from "./platform/Platform";
import { useCollectionFilter } from "./hooks/useCollectionFilter";
import {
  type Entry,
  type Feed,
  type NewFeedList,
  type Site,
  type Topic,
} from "./types";

const SIDEBAR_SETTLE_MS = 2000;

export function AppLayout({
  libraryBadgeRef,
}: {
  libraryBadgeRef?: (element: HTMLSpanElement | null) => void;
}) {
  useStartupFeedRefresh();
  const layoutMotion = useLayoutMotion();
  const { selectCollection, search, clearSearch, state } = useRouter();
  const indexing = useEmbeddingStartupState() !== "disabled";
  useEffect(() => {
    if (indexing) return;
    if (search !== undefined) clearSearch();
  }, [clearSearch, indexing, search]);
  const { filter, setFilter, setLibraryFilter } = useCollectionFilter();
  const [newFeed, setNewFeed] = useState<NewFeedList>();
  const startupView = useRestoreStartupView(setFilter, setLibraryFilter);
  const [checkingList, setCheckingList] = useState(false);
  const appRef = useRef<HTMLDivElement>(null);
  const readingSpaceRef = useRef<HTMLDivElement>(null);
  const sidebarWidth = useRef(0);
  const listWidth = useRef(0);
  const [searchDrawer, setSearchDrawer] = useState(false);
  const [articleNarrow, setArticleNarrow] = useState(false);
  // On iOS, the Fullscreen button and a swipe on the list show the article over
  // the whole window, selected or not, even when it fits beside the list.
  const [fullscreen, setFullscreen] = useState(false);
  const returnToFullscreenButton = useRef(false);
  const articleDrawer = articleNarrow || fullscreen;
  // Apart from the drawer, so that the button can leave while it slides out.
  const [closeInToolbar, setCloseInToolbar] = useState(false);
  const [drawerActions, setDrawerActions] = useState<HTMLElement | null>(null);
  const drag = useWindowDrag();
  const [articleOpen, setArticleOpen] = useState(false);
  const returnArticleFocus = useRef<(() => void) | null>(null);
  const restoreArticleFocus = useRef(false);
  // The router changes the article in a transition. Opening the drawer in one too
  // shows both at once, rather than the previous article first.
  const activateContent = useCallback(
    () => startTransition(() => setArticleOpen(true)),
    []
  );
  const { showSidebar, setShowSidebar } = useAppearance();
  const setExpandedList = useContext(ExpandedListContext)?.setExpandedList;
  const [tagsRequest, setTagsRequest] = useState(0);
  const handledTagsRequest = useRef(0);
  // The Sidebar sliding in can turn the article into a drawer, which would
  // open over it. Hold the drawer closed while that happens.
  const [holdArticle, setHoldArticle] = useState(false);
  useEffect(() => {
    if (!holdArticle) return;
    const timer = setTimeout(() => setHoldArticle(false), SIDEBAR_SETTLE_MS);
    return () => clearTimeout(timer);
  }, [holdArticle, tagsRequest]);
  const showTagsInSidebar = useCallback(() => {
    // The article does not cover the Sidebar, and focus goes there instead.
    setArticleOpen(false);
    setFullscreen(false);
    returnToFullscreenButton.current = false;
    setCloseInToolbar(false);
    setShowSidebar(true);
    setExpandedList?.("TAGS");
    setTagsRequest((request) => request + 1);
    setHoldArticle(true);
  }, [setShowSidebar, setExpandedList]);
  const articlePaneRef = useRef<HTMLDivElement>(null);
  const slideArticle = useSlideArticle(
    articlePaneRef,
    readingSpaceRef,
    articleNarrow
  );
  const dismissArticle = useCallback(() => {
    setCloseInToolbar(false);
    slideArticle("out", () => {
      // A narrow window closes the article, and its button with it.
      const returnToButton = returnToFullscreenButton.current && !articleNarrow;
      returnToFullscreenButton.current = false;
      restoreArticleFocus.current = !returnToButton;
      setArticleOpen(false);
      setFullscreen(false);
      if (returnToButton)
        requestAnimationFrame(() =>
          articlePaneRef.current
            ?.querySelector<HTMLElement>("[data-testid='article-fullscreen']")
            ?.focus()
        );
    });
  }, [slideArticle, articleNarrow]);
  const showFullscreen = useCallback(() => {
    setFullscreen(true);
    setArticleOpen(true);
    setCloseInToolbar(true);
  }, []);
  const openFullscreen = useCallback(() => {
    returnToFullscreenButton.current = true;
    showFullscreen();
  }, [showFullscreen]);
  const readingPane = useMemo(
    () => ({
      activate: activateContent,
      returnFocus: returnArticleFocus,
      showTagsInSidebar,
      // Fullscreen keeps the toolbar whole, so nothing in it jumps.
      drawerActions: articleNarrow ? drawerActions : null,
      dismiss: articleDrawer ? dismissArticle : undefined,
      closeInToolbar: closeInToolbar && !articleNarrow,
      openFullscreen,
    }),
    [
      activateContent,
      showTagsInSidebar,
      articleDrawer,
      articleNarrow,
      drawerActions,
      dismissArticle,
      closeInToolbar,
      openFullscreen,
    ]
  );
  useEffect(() => {
    if (articleOpen || !restoreArticleFocus.current) return;
    restoreArticleFocus.current = false;
    returnArticleFocus.current?.();
  }, [articleOpen]);
  const hasContent = !!(state.entryId || state.url);
  const [previousPresentation, setPreviousPresentation] = useState({
    articleDrawer,
    hasContent,
  });
  if (
    previousPresentation.articleDrawer !== articleDrawer ||
    previousPresentation.hasContent !== hasContent
  ) {
    setPreviousPresentation({ articleDrawer, hasContent });
    if (articleDrawer && hasContent && !holdArticle) setArticleOpen(true);
  }
  const articleModalOpen =
    articleDrawer && articleOpen && (hasContent || fullscreen);
  const wasNarrow = useRef(articleNarrow);
  const wasOpen = useRef(false);
  useLayoutEffect(() => {
    // An article already on screen stays there when the window gets narrow.
    const becameNarrow = articleNarrow && !wasNarrow.current;
    wasNarrow.current = articleNarrow;
    const opened = articleModalOpen && !wasOpen.current;
    wasOpen.current = articleModalOpen;
    if (opened && !becameNarrow) slideArticle("in");
  }, [articleModalOpen, slideArticle, articleNarrow]);
  const swipeSidebar = useSwipe((direction) => {
    if (direction === "left") setShowSidebar(false);
  });
  const swipeList = useSwipe((direction) => {
    if (direction === "right") setShowSidebar(true);
    else showFullscreen();
  });
  useEffect(() => {
    if (handledTagsRequest.current === tagsRequest) return;
    if (!showSidebar || articleModalOpen) return;
    handledTagsRequest.current = tagsRequest;
    // A short window has a list selector in place of the section headers.
    const control = [
      "[data-testid='sidebar-tags-toggle']",
      "[data-testid='sidebar-list-selector'] [role='combobox']",
    ]
      .map((selector) => appRef.current?.querySelector<HTMLElement>(selector))
      .find((element) => element && !element.closest("[inert]"));
    control?.focus();
  }, [tagsRequest, showSidebar, articleModalOpen]);
  const [autoHideSidebar] = useState(false);

  const platform = usePlatform();
  const readingHistory = useHistoryNavigation();
  const [clearHistoryOpen, setClearHistoryOpen] = useState(false);

  const [, abortControllerRef] = useAbortController();
  const { pushError } = useErrorSink();
  const [editingTopic, setEditingTopic] = useState<Topic | null>(null);
  const [isAddingTopic, setIsAddingTopic] = useState(false);
  const [addTopicTitle, setAddTopicTitle] = useState("");
  const [editingSite, setEditingSite] = useState<Site | null>(null);
  const [editingFeed, setEditingFeed] = useState<Feed | null>(null);
  const [isAddingFeed, setIsAddingFeed] = useState(false);
  const [newFolder, setNewFolder] = useState<FolderDraft>();
  const { setEditing: setEditingSmartFolder } = useSmartFolders();
  const addActions: AddActions = {
    feeds: [
      {
        testId: "add-feed",
        label: "New Feed…",
        run: () => setIsAddingFeed(true),
      },
    ],
    topics: [
      {
        testId: "add-topic",
        label: "New Topic…",
        run: () => setIsAddingTopic(true),
      },
    ],
    favorites: [
      {
        testId: "create-folder",
        label: "New Folder…",
        run: () => {
          setNewFolder({ parent: null, title: "" });
          setExpandedList?.("FAVORITES");
        },
      },
      {
        testId: "create-smart-folder",
        label: "New Smart Folder…",
        run: () => {
          setEditingSmartFolder(null);
          setExpandedList?.("FAVORITES");
        },
      },
    ],
  };

  const { requestTopics, createTopic, saveTopic, reloadTopic, deleteTopic } =
    useTopics(abortControllerRef);

  const { requestFeeds, addFeed, updateFeedSettings, deleteFeed } =
    useFeeds(abortControllerRef);

  const closeEditTopic = useCallback(() => {
    setEditingTopic(null);
    setIsAddingTopic(false);
    setAddTopicTitle("");
  }, []);

  useEffect(
    () =>
      onDocumentConflict(({ kind, id }) => {
        if (kind !== "topic") return;
        void reloadTopic(id)
          .then(() => {
            setEditingTopic((current) => (current?.id === id ? null : current));
          })
          .catch((error: unknown) => {
            pushError({
              code: "app:error",
              message: "Couldn’t reload the topic from its saved file.",
              detail: String(error),
            });
          });
      }),
    [reloadTopic, pushError]
  );

  const handleSaveSearchAsTopic = useCallback((title: string) => {
    setAddTopicTitle(title);
    setIsAddingTopic(true);
  }, []);

  const handleSaveTopic = useCallback(
    (title: string, summary: string, threshold: number) =>
      editingTopic
        ? saveTopic({ ...editingTopic, title, summary, threshold })
        : createTopic({ title, summary, threshold }),
    [editingTopic, saveTopic, createTopic]
  );

  const handleTopicSaved = useCallback(
    async (topic: Topic) => {
      await requestTopics().catch(pushError);
      selectCollection(topic);
    },
    [requestTopics, selectCollection, pushError]
  );

  const handleDeleteTopic = useCallback(
    async (topic: Topic, smartFolderIds: string[]) => {
      await deleteTopic(topic.id, smartFolderIds);
      // Favorite lived in the topic `.md`; deleting the file removes it. No separate cleanup.
      await requestTopics();
    },
    [deleteTopic, requestTopics]
  );

  const closeEditFeed = useCallback(() => {
    setEditingFeed(null);
    setIsAddingFeed(false);
  }, []);

  const handleFeedSaved = useCallback(
    async (feed: Feed, added: boolean, entries?: Entry[]) => {
      await requestFeeds().catch(pushError);
      if (!added) return;
      setNewFeed(entries && { feedId: feed.id, entries });
      if (entries)
        void platform
          .getLibrary()
          .then((library) => saveNewFeedList(library, feed.id, entries));
      selectCollection(feed);
    },
    [requestFeeds, selectCollection, pushError, platform]
  );

  const handleDeleteFeed = useCallback(
    async (feed: { url: string; id: string }) => {
      await deleteFeed(feed.url);
      // Favorite lived in the feed `.atom`; deleting the file removes it. No separate cleanup.
      await requestFeeds();
    },
    [deleteFeed, requestFeeds]
  );

  useLayoutEffect(() => {
    const element = readingSpaceRef.current;
    if (!element) return;
    const measure = () => {
      const rootSize = parseFloat(
        getComputedStyle(document.documentElement).fontSize
      );
      const style = getComputedStyle(element);
      const available =
        element.getBoundingClientRect().width -
        parseFloat(style.borderLeftWidth) -
        parseFloat(style.borderRightWidth);
      setSearchDrawer(
        available < getLayoutWidth(element, "--search-inline-min") * rootSize
      );
      setArticleNarrow(
        available < getLayoutWidth(element, "--reader-width-min") * rootSize
      );
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    observer.observe(document.documentElement);
    measure();
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    requestFeeds();
  }, [requestFeeds]);

  useEffect(() => {
    requestTopics();
  }, [requestTopics]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    platform
      .onClearHistory(() => setClearHistoryOpen(true))
      .then((fn) => {
        unlisten = fn;
      });
    return () => unlisten?.();
  }, [platform]);

  return (
    <ReadingPaneContext.Provider value={readingPane}>
      <div className={css.Root}>
        <HistoryNavigationMenu />
        {indexing && <FavoritesMenu />}
        <TitleBar className={css.TitleBar} />

        <div ref={appRef} className={css.App}>
          <Collapse
            className={css.SidebarCollapse}
            classes={{
              wrapper: css.SidebarCollapseFill,
              wrapperInner: css.SidebarCollapseFill,
            }}
            in={showSidebar && !autoHideSidebar}
            orientation="horizontal"
            {...layoutMotion}
            unmountOnExit
          >
            <div
              id="sidebar-column"
              className={css.SidebarColumn}
              inert={articleModalOpen || !showSidebar}
              {...swipeSidebar}
            >
              <Sidebar
                libraryBadgeRef={libraryBadgeRef}
                checkingList={checkingList}
                historyYears={
                  readingHistory?.enabled
                    ? (readingHistory.years ?? [])
                    : undefined
                }
                addActions={addActions}
                onEditFeed={setEditingFeed}
                onEditTopic={setEditingTopic}
                onEditSite={setEditingSite}
              />
              <ColumnResizeHandle
                name="Sidebar width"
                target="sidebar-column"
                widthRef={sidebarWidth}
                property="--sidebar-width"
                minProperty="--sidebar-width-min"
                maxProperty="--sidebar-width-max"
                defaultProperty="--sidebar-width-default"
              />
            </div>
          </Collapse>

          <div
            id="entity-list-column"
            className={css.ListColumn}
            inert={articleModalOpen}
            {...swipeList}
          >
            <SmartFolderDialog />
            <EntityList
              startupView={startupView}
              newFeed={newFeed}
              onCheckingChange={setCheckingList}
              filter={filter}
              className={css.EntityList}
              isSelectableHeader={autoHideSidebar || !showSidebar}
              addActions={addActions}
              onEditFeed={setEditingFeed}
              onEditTopic={setEditingTopic}
              onEditSite={setEditingSite}
            />

            <ColumnResizeHandle
              name="Article list width"
              target="entity-list-column"
              widthRef={listWidth}
              property="--list-width"
              minProperty="--list-width-min"
              maxProperty="--list-width-max"
              defaultProperty="--list-width-default"
            />
          </div>
          <div
            ref={readingSpaceRef}
            className={css.ReadingSpace}
            data-testid="reading-space"
          >
            <Modal
              disablePortal
              keepMounted
              disableRestoreFocus
              container={() => readingSpaceRef.current}
              open={articleModalOpen}
              aria-hidden={articleDrawer && !articleModalOpen}
              onClose={dismissArticle}
              className={articleDrawer ? css.ArticleModal : css.InlineArticle}
              slotProps={{
                backdrop: {
                  ...{ "data-testid": "article-backdrop" },
                  transitionDuration: 0,
                },
              }}
            >
              <div
                ref={articlePaneRef}
                className={cx(
                  articleDrawer ? css.ArticleDrawer : css.ArticlePane,
                  articleDrawer && isIos && css.Fullscreen
                )}
                data-testid="article-pane"
                data-presentation={articleDrawer ? "drawer" : "inline"}
                role={articleDrawer ? "dialog" : undefined}
                aria-modal={articleModalOpen || undefined}
                aria-label={articleDrawer ? "Article" : undefined}
                inert={articleDrawer && !articleModalOpen}
                tabIndex={-1}
              >
                <div
                  {...drag}
                  className={css.DrawerTitlebar}
                  hidden={!articleNarrow}
                >
                  <div ref={setDrawerActions} className={css.DrawerActions} />
                  <IconButton
                    size="large"
                    title="Close article"
                    data-testid="close-article"
                    aria-label="Close article"
                    onClick={dismissArticle}
                  >
                    <CloseIcon small />
                  </IconButton>
                </div>
                <EntityView
                  className={css.EntityView}
                  searchBeside={search !== undefined && !searchDrawer}
                />
              </div>
            </Modal>
            {indexing && (
              <Collapse
                className={css.SearchFrame}
                in={search !== undefined}
                orientation="horizontal"
                {...layoutMotion}
              >
                <SearchPanel
                  drawer={searchDrawer}
                  open={search !== undefined}
                  onClose={clearSearch}
                >
                  <SearchResultList
                    searchQuery={search ?? ""}
                    onSaveAsTopic={handleSaveSearchAsTopic}
                  />
                </SearchPanel>
              </Collapse>
            )}
          </div>
        </div>

        <EditTopicDialog
          open={indexing && (editingTopic !== null || isAddingTopic)}
          topic={editingTopic}
          initialTitle={addTopicTitle}
          onClose={closeEditTopic}
          onSave={handleSaveTopic}
          onSaved={handleTopicSaved}
          onOpenTopic={selectCollection}
          onDelete={handleDeleteTopic}
        />

        <EditSiteDialog
          site={editingSite}
          onClose={() => setEditingSite(null)}
        />

        <FolderDialog draft={newFolder} onChange={setNewFolder} />

        <EditFeedDialog
          open={editingFeed !== null || isAddingFeed}
          feed={editingFeed}
          onClose={closeEditFeed}
          onAdd={addFeed}
          onUpdateSettings={updateFeedSettings}
          onSaved={handleFeedSaved}
          onDelete={handleDeleteFeed}
        />

        <ClearWebsiteDataAlert
          open={clearHistoryOpen}
          onClose={() => setClearHistoryOpen(false)}
        />
      </div>
    </ReadingPaneContext.Provider>
  );
}
