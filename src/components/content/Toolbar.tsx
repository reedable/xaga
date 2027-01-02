import {
  Collapse,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  Menu,
  MenuItem,
  Popover,
  useMediaQuery,
} from "@mui/material";
import { createPortal } from "react-dom";
import { Alert } from "../controls/Alert";
import { Sheet } from "../controls/Sheet";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { DialogForm } from "../controls/DialogForm";
import { IconButton } from "../controls/IconButton";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import QRCode from "react-qr-code";
import colorCss from "../../colors.module.css";
import useAbortController from "../../hooks/useAbortController";
import type { ArticleLoad, TrackLoad } from "../../hooks/useArticleLoads";
import { useArticles } from "../../hooks/useArticles";
import { useBookmarks } from "../../hooks/useBookmarks";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import useEntries from "../../hooks/useEntries";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import useRouter from "../../hooks/useRouter";
import { errorMessage } from "../../platform/errors";
import { announceArticleMoved, onArticleMoved } from "../../events/trash";
import { usePlatform } from "../../platform/Platform";
import { useFavorites } from "../../providers/FavoritesContext";
import FavoriteDestination, {
  favoritePlacement,
  topLevel,
} from "../dialogs/FavoriteDestination";
import { isArticle, type Entry, type HtmlReaderView } from "../../types";
import FaviconLoadError from "../../utils/FaviconLoadError";
import { isLocalFaviconReference } from "../../utils/isLocalFaviconReference";
import { useReadingPane } from "../../providers/ReadingPaneContext";
import { AddressBar } from "../AddressBar";
import { LeftChevron, RightChevron } from "../icons/Chevrons";
import { SiteIcon, TrashIcon } from "../collectionIcons";
import { BookmarkIcon } from "../icons/BookmarkIcon";
import { CircleIcon } from "../icons/CircleIcon";
import { CloseIcon } from "../icons/CloseIcon";
import { FullscreenIcon } from "../icons/FullscreenIcon";
import { InfoIcon } from "../icons/InfoIcon";
import { OpenInBrowserIcon } from "../icons/OpenInBrowserIcon";
import { PageIcon } from "../icons/PageIcons";
import { QrCodeIcon } from "../icons/QrCodeIcon";
import { RefreshIcon } from "../icons/RefreshIcon";
import { SearchIcon } from "../icons/SearchIcon";
import { ShareIcon } from "../icons/ShareIcon";
import { StarIcon } from "../icons/StarIcon";
import { SummaryIcon } from "../icons/SummaryIcon";
import { ArticleLoadProgress } from "./ArticleLoadProgress";
import {
  ToolbarCapsule,
  ToolbarCircleButton,
  ToolbarDivider,
} from "../ToolbarControls";
import { ToolbarButtonGroup } from "../ToolbarButtonGroup";
import { isIos } from "../../utils/isIos";
import { ArticleComment } from "./ArticleComment";
import { ColorSwatches } from "./ColorSwatches";
import cx from "../../utils/cx";
import css from "./Toolbar.module.css";
import Dropdown from "../Dropdown";
import dropdownCss from "../Dropdown.module.css";
import type { RowContextMenu } from "../sidebar/useRowContextMenu";

/** The toolbar takes two rows when it is narrower than this. In one row, it
 *  leaves about 7rem for the address beside the view's icon and four buttons. */
const TWO_ROWS_BELOW_REM = 31;

interface ToolbarProps {
  reload: (() => void) | null;
  /** Stops the page load that is running to open or reload the article, if any. */
  stopLoading?: (() => void) | null;
  reloading?: boolean;
  /** The page load to show in the address bar, if any. */
  articleLoad?: ArticleLoad;
  trackLoad: TrackLoad;
  inspectorOpener?: RefObject<HTMLButtonElement | null>;
  /** Opens the Inspector's drawer, or shows and hides the Inspector beside the article. */
  onOpenInspector?: () => void;
  inspectorOpen?: boolean;
  /** Whether the Inspector is shown beside the article. Undefined where it opens in a drawer. */
  inspectorBeside?: boolean;
  articleView?: {
    value: HtmlReaderView;
    onChange: (view: HtmlReaderView) => void;
  };
  /** The article's context menu, which offers the toolbar's actions. */
  contextMenu?: Pick<RowContextMenu, "close" | "menuProps">;
}

export function Toolbar({
  reload,
  stopLoading,
  reloading = false,
  articleLoad,
  trackLoad,
  inspectorOpener,
  onOpenInspector,
  inspectorOpen,
  inspectorBeside,
  articleView,
  contextMenu,
}: ToolbarProps) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const platform = usePlatform();
  const { favorites, setFavorite } = useFavorites();
  const libraryReadOnly = useLibraryReadOnly();
  const [movingArticle, setMovingArticle] = useState(false);
  const [restoreOffer, setRestoreOffer] = useState<Entry | null>(null);
  const [savingFavorite, setSavingFavorite] = useState(false);
  const embeddingStartupState = useEmbeddingStartupState();
  const { pushError } = useErrorSink();
  const {
    goBack: back,
    goForward: forward,
    canGoBack,
    canGoForward,
    selectUrl,
    state,
    invokeSearch,
    clearSearch,
    search,
  } = useRouter();
  const isSearchOpen = typeof search === "string";
  const [, abortControllerRef] = useAbortController();
  const {
    addBookmark,
    deleteBookmark,
    loading: marking,
    error: markingError,
  } = useBookmarks(abortControllerRef);
  const [bookmarkAnchor, setBookmarkAnchor] = useState<{
    button: HTMLButtonElement;
    entryId: string;
  } | null>(null);
  const { markEntryRead, markEntryUnread } = useEntries(abortControllerRef);
  const { onBookmarkChanged, onUnreadChanged, onFaviconChanged } = useEvents();
  const { loadArticleByUrl } = useArticles(abortControllerRef);

  const { url, entryId } = state;
  const [pendingDeletionEntryId, setPendingDeletionEntryId] =
    useState<string>();
  const [latestEntry, setLatestEntry] = useState<Entry | null>(null);
  const [favicon, setFavicon] = useState<{
    reference: string;
    data: string | null;
  } | null>(null);

  // Reset on navigation so button states stay cleared until the current
  // entry is loaded; a lingering latestEntry from a previous visit to the
  // same entry may hold stale flags.
  const [lastEntryId, setLastEntryId] = useState(entryId);
  if (lastEntryId !== entryId) {
    setLastEntryId(entryId);
    setLatestEntry(null);
    setBookmarkAnchor(null);
    setPendingDeletionEntryId(undefined);
    setFavicon(null);
  }

  const entry = useMemo(
    () =>
      latestEntry && latestEntry.id === entryId
        ? {
            ...latestEntry,
            isFavorite: favorites.some(
              (favorite) => favorite.type === "entry" && favorite.id === entryId
            ),
          }
        : null,
    [latestEntry, entryId, favorites]
  );

  const inTrash = isArticle(entry) && !!entry.isTrashed;
  const isLibraryReadOnly = libraryReadOnly || inTrash;
  useEffect(
    () =>
      onArticleMoved((article) => {
        if (article.id === entryId) setLatestEntry(article);
      }),
    [entryId]
  );

  const changeTrashLocation = useCallback(
    async (id: string, trashed: boolean) => {
      if (libraryReadOnly || movingArticle) return;
      setMovingArticle(true);
      try {
        const article = await platform.setArticleTrashed(id, trashed);
        announceArticleMoved(article);
        return article;
      } catch (error) {
        pushError(error);
      } finally {
        setMovingArticle(false);
      }
    },
    [libraryReadOnly, movingArticle, platform, pushError]
  );

  // Only persisted local references may supply an icon. Never render a stored
  // remote URL directly: that would fetch from the privileged main window.
  const storedFavicon = isArticle(entry) ? entry.favicon : null;
  const isLocalFaviconRef = isLocalFaviconReference(storedFavicon);
  const displayFavicon =
    isLocalFaviconRef && favicon && favicon.reference === storedFavicon
      ? favicon.data
      : null;

  const shareButtonRef = useRef<HTMLButtonElement>(null);
  const bookmarkButtonRef = useRef<HTMLButtonElement>(null);
  const restoreButtonRef = useRef<HTMLButtonElement>(null);
  const focusRestoreAfterMove = useRef(false);
  // The Share button that opened Move to Trash is removed once the article is
  // in Trash, so focus moves to Restore when it becomes enabled.
  useEffect(() => {
    if (!inTrash || movingArticle || libraryReadOnly) return;
    if (!focusRestoreAfterMove.current) return;
    focusRestoreAfterMove.current = false;
    restoreButtonRef.current?.focus();
  }, [inTrash, movingArticle, libraryReadOnly]);
  const [shareAnchor, setShareAnchor] = useState<HTMLElement | null>(null);
  /** Closes the menu that an item was chosen in: Share or the context menu. */
  const closeMenus = () => {
    setShareAnchor(null);
    contextMenu?.close();
  };
  const [qrOpen, setQrOpen] = useState(false);

  // In a drawer, the view and the article's actions are beside the window
  // buttons. In a narrow pane, they have a row of their own. Reload stays in the
  // address bar, because it acts on the address.
  const readingPane = useReadingPane();
  const drawerActions = readingPane?.drawerActions;
  const toolbarRef = useRef<HTMLDivElement>(null);
  const [twoRows, setTwoRows] = useState(false);
  useLayoutEffect(() => {
    const toolbar = toolbarRef.current;
    if (!toolbar) return;
    const measure = () => {
      const rootSize = parseFloat(
        getComputedStyle(document.documentElement).fontSize
      );
      const { width } = toolbar.getBoundingClientRect();
      // A hidden toolbar has no width.
      if (width) setTwoRows(width < TWO_ROWS_BELOW_REM * rootSize);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(toolbar);
    return () => observer.disconnect();
  }, []);
  const actionsPlace = drawerActions
    ? "drawer"
    : twoRows
      ? "row"
      : "address bar";
  // The buttons that these opened from are replaced when they move, so they
  // close in the same render.
  const [placeBefore, setPlaceBefore] = useState(actionsPlace);
  if (actionsPlace !== placeBefore) {
    setPlaceBefore(actionsPlace);
    setShareAnchor(null);
    setBookmarkAnchor(null);
    setQrOpen(false);
  }
  const [favoriteDialog, setFavoriteDialog] = useState<{
    id: string;
    selection: string;
  } | null>(null);
  const favoriteInFlight = useRef(false);
  const [favoriteError, setFavoriteError] = useState<string>();

  const handleSearchToggle = useCallback(() => {
    if (isSearchOpen) clearSearch();
    else invokeSearch("");
  }, [isSearchOpen, invokeSearch, clearSearch]);

  const changeBookmark = useCallback(
    async (color: string | null) => {
      if (!entry || marking || isLibraryReadOnly) return;
      const updated =
        color === null
          ? await deleteBookmark(entry)
          : await addBookmark(entry, color);
      if (updated) {
        setLatestEntry((current) =>
          current?.id === updated.entry.id ? updated.entry : current
        );
        setPendingDeletionEntryId(
          embeddingStartupState !== "disabled" &&
            !updated.indexUpdated &&
            color === null
            ? updated.entry.id
            : undefined
        );
        setBookmarkAnchor((current) =>
          current === bookmarkAnchor ? null : current
        );
      }
    },
    [
      entry,
      marking,
      isLibraryReadOnly,
      addBookmark,
      deleteBookmark,
      embeddingStartupState,
      bookmarkAnchor,
    ]
  );
  useEffect(() => {
    if (markingError) pushError(markingError);
  }, [markingError, pushError]);
  useEffect(() => {
    const close = () => setBookmarkAnchor(null);
    window.addEventListener("blur", close);
    return () => window.removeEventListener("blur", close);
  }, []);

  const saveFavorite = useCallback(
    async (id: string, selection?: string) => {
      if (isLibraryReadOnly || favoriteInFlight.current) return;
      favoriteInFlight.current = true;
      setSavingFavorite(true);
      setFavoriteError(undefined);
      try {
        const target = { type: "entry", id } as const;
        if (selection === undefined) await setFavorite(target, false);
        else
          await setFavorite(target, true, favoritePlacement(selection, false));
        setFavoriteDialog(null);
      } catch (error) {
        if (selection !== undefined) setFavoriteError(errorMessage(error));
        pushError(error);
      } finally {
        favoriteInFlight.current = false;
        setSavingFavorite(false);
      }
    },
    [isLibraryReadOnly, setFavorite, pushError]
  );

  const toggleRead = useCallback(async () => {
    if (!entry || isLibraryReadOnly) return;
    if (entry.isUnread) await markEntryRead(entry.id);
    else await markEntryUnread(entry.id);
  }, [entry, markEntryRead, markEntryUnread, isLibraryReadOnly]);

  const handleNavigate = useCallback(
    async (inputUrl: string) => {
      if (!/^https?:\/\//i.test(inputUrl)) inputUrl = `https://${inputUrl}`;
      if (!libraryReadOnly) {
        try {
          const saved = await platform.findArticle(
            abortControllerRef.current.signal,
            inputUrl
          );
          if (saved?.isTrashed) {
            setRestoreOffer(saved);
            return;
          }
        } catch (error) {
          pushError(error);
          return;
        }
      }
      selectUrl(inputUrl);
    },
    [abortControllerRef, libraryReadOnly, platform, pushError, selectUrl]
  );

  const handleShowOriginalSite = useCallback(async () => {
    if (!url) return;
    await trackLoad(url, abortControllerRef.current.signal, () =>
      loadArticleByUrl(url, true)
    );
  }, [abortControllerRef, url, loadArticleByUrl, trackLoad]);

  const handleOpenInBrowser = () => {
    if (!url) return;
    closeMenus();
    platform.openUrl(url);
  };

  const handleQrOpen = () => {
    closeMenus();
    setQrOpen(true);
  };
  const handleQrClose = useCallback(() => setQrOpen(false), []);

  useEffect(() => {
    if (!entryId) return;
    const controller = new AbortController();
    platform
      .readArticle(controller.signal, entryId)
      .then((article) => {
        if (controller.signal.aborted) return;
        setLatestEntry((prev) => (prev?.id === entryId ? prev : article));
      })
      .catch(() => {});
    return () => controller.abort();
  }, [entryId, platform]);

  // The favicon is fetched by an isolated loader and stored in the library, so displaying it makes no network request from this
  // privileged window. The bytes come back over IPC.
  useEffect(() => {
    if (!entry || !storedFavicon) return;
    const reportFailure = () => pushError(new FaviconLoadError(entry.url));
    if (!isLocalFaviconRef) {
      reportFailure();
      return;
    }

    const controller = new AbortController();
    platform
      .readEntryImages(controller.signal, entry.id, [storedFavicon])
      .then(([dataUri]) => {
        if (controller.signal.aborted) return;
        setFavicon({ reference: storedFavicon, data: dataUri ?? null });
        if (!dataUri) reportFailure();
      })
      .catch(() => {
        if (!controller.signal.aborted) reportFailure();
      });
    return () => controller.abort();
  }, [entry, storedFavicon, isLocalFaviconRef, platform, pushError]);

  useEffect(
    () =>
      onBookmarkChanged((entry) => {
        if (entry.id === entryId)
          setLatestEntry((current) => ({
            ...entry,
            isFavorite: current?.isFavorite ?? entry.isFavorite,
          }));
      }),
    [onBookmarkChanged, entryId]
  );
  useEffect(
    () =>
      onFaviconChanged((article) => {
        if (article.id === entryId) setLatestEntry(article);
        // Another article's load replaced the icon that this one also uses.
        else if (article.favicon === storedFavicon)
          setLatestEntry((current) => current && { ...current });
      }),
    [onFaviconChanged, entryId, storedFavicon]
  );
  useEffect(
    () =>
      onUnreadChanged((entries) => {
        const entry = entries.find((entry) => entry.id === entryId);
        if (entry)
          setLatestEntry((current) => ({
            ...entry,
            isFavorite: current?.isFavorite ?? entry.isFavorite,
          }));
      }),
    [onUnreadChanged, entryId]
  );

  const articleViewLabel =
    articleView?.value === "reader" ? "Reader" : "Summary";

  const viewSelect = articleView && (
    <Dropdown
      large
      className={css.ArticleView}
      name="article-view"
      data-testid="article-view"
      value={articleView.value}
      MenuProps={{ className: css.ArticleViewMenu }}
      SelectDisplayProps={{
        "aria-label": `Article view, ${articleViewLabel}`,
      }}
      renderValue={(value) => (
        <>
          {value === "reader" ? (
            <PageIcon className={css.ArticleViewIcon} />
          ) : (
            <SummaryIcon className={css.ArticleViewIcon} />
          )}
          <span className={css.ArticleViewLabel}>{articleViewLabel}</span>
        </>
      )}
      onChange={(event) => {
        const view = event.target.value;
        if (view === "summary" || view === "reader") {
          articleView.onChange(view);
        }
      }}
    >
      <MenuItem value="summary">Summary</MenuItem>
      <MenuItem value="reader">Reader</MenuItem>
    </Dropdown>
  );
  const handleRestore = () => {
    if (entry) void changeTrashLocation(entry.id, false);
  };
  const trashStatus = inTrash && entry && (
    <>
      <span role="status" className={css.TrashStatus}>
        In Trash
      </span>
      <Button
        variant="primary"
        capsule
        className={css.Restore}
        ref={restoreButtonRef}
        data-testid="restore-article"
        disabled={libraryReadOnly || movingArticle}
        onClick={handleRestore}
      >
        Restore
      </Button>
    </>
  );
  const reloadDisabled =
    !stopLoading && (!reload || isLibraryReadOnly || isIos);
  const handleReload = () => (stopLoading ?? reload)?.();
  const reloadButton = !inTrash && (
    <>
      {/* As in Safari, one button reloads the page and stops its load.
                      The native macOS tooltip is the only one. A MUI Tooltip here
                      would stack a second one on top of it. */}
      <span>
        <IconButton
          data-testid="refresh"
          size="large"
          onClick={(event) => {
            // The second click of a double-click would undo the first.
            if (event.detail > 1) return;
            handleReload();
          }}
          disabled={reloadDisabled}
          title={
            stopLoading
              ? "Stop loading this page"
              : isLibraryReadOnly
                ? "This library is read-only"
                : isIos
                  ? "Xaga on iPhone and iPad can’t load websites"
                  : "Reload this page"
          }
          aria-label={
            stopLoading ? "Stop loading this page" : "Reload this page"
          }
        >
          {stopLoading ? <CloseIcon small /> : <RefreshIcon small />}
        </IconButton>
      </span>
      <span role="status" className={css.ScreenReaderOnly}>
        {reloading ? "Reload in progress…" : ""}
      </span>
    </>
  );
  // The Share menu and the context menu both offer these.
  const openInBrowserItem = (
    <MenuItem
      data-testid="open-browser"
      disabled={!url}
      onClick={handleOpenInBrowser}
    >
      <OpenInBrowserIcon className={css.MenuIcon} />
      Open in Default Browser
    </MenuItem>
  );
  const qrItem = (
    <MenuItem data-testid="show-qr" disabled={!url} onClick={handleQrOpen}>
      <QrCodeIcon className={css.MenuIcon} />
      Show QR Code
    </MenuItem>
  );
  const favoriteItem = embeddingStartupState !== "disabled" && (
    <MenuItem
      data-testid="favorite-toggle"
      disabled={!entry || isLibraryReadOnly || savingFavorite}
      onClick={() => {
        closeMenus();
        if (!entry) return;
        if (entry.isFavorite) void saveFavorite(entry.id);
        else {
          setFavoriteError(undefined);
          setFavoriteDialog({ id: entry.id, selection: topLevel });
        }
      }}
    >
      <StarIcon filled={entry?.isFavorite} className={css.MenuIcon} />
      {entry?.isFavorite ? "Remove from Favorites" : "Add to Favorites"}
    </MenuItem>
  );
  const readItem = (
    <MenuItem
      data-testid="toggle-read"
      disabled={!entry || isLibraryReadOnly}
      title={isLibraryReadOnly ? "This library is read-only" : undefined}
      onClick={() => {
        closeMenus();
        void toggleRead();
      }}
    >
      <CircleIcon filled={entry?.isUnread} className={css.MenuIcon} />
      {entry?.isUnread ? "Mark as Read" : "Mark as Unread"}
    </MenuItem>
  );
  const trashItem = entry && !inTrash && (
    <MenuItem
      data-testid="move-article-to-trash"
      disabled={libraryReadOnly || movingArticle}
      onClick={async () => {
        closeMenus();
        focusRestoreAfterMove.current = true;
        const moved = await changeTrashLocation(entry.id, true);
        if (!moved) focusRestoreAfterMove.current = false;
      }}
    >
      <TrashIcon className={css.MenuIcon} />
      Move to Trash
    </MenuItem>
  );
  const openBookmark = () => {
    const button = bookmarkButtonRef.current;
    if (!entry || !button) return;
    button.focus({ preventScroll: true });
    setBookmarkAnchor({ button, entryId: entry.id });
  };
  const articleActions = (
    <>
      {!inTrash && (
        <>
          <IconButton
            title="Share"
            data-testid="share"
            ref={shareButtonRef}
            size="large"
            onClick={(event) => setShareAnchor(event.currentTarget)}
            disabled={!url}
            aria-label="Share"
            aria-haspopup="menu"
            aria-expanded={!!shareAnchor}
            aria-controls={shareAnchor ? "toolbar-share-menu" : undefined}
          >
            <ShareIcon small />
          </IconButton>

          <Menu
            id="toolbar-share-menu"
            anchorEl={shareAnchor}
            open={!!shareAnchor}
            onClose={() => setShareAnchor(null)}
            transitionDuration={0}
            slotProps={{ list: { "aria-label": "Share" } }}
          >
            {openInBrowserItem}
            {qrItem}
            <Divider />
            {favoriteItem}
            {readItem}
            {trashItem && <Divider />}
            {trashItem}
          </Menu>

          <span title="Article comment and bookmark">
            <IconButton
              data-testid="bookmark-toggle"
              size="large"
              ref={bookmarkButtonRef}
              onClick={openBookmark}
              disabled={!entry}
              aria-label="Article comment and bookmark"
              aria-haspopup="dialog"
              aria-expanded={!!bookmarkAnchor}
              className={cx(
                css.BookmarkButton,
                entry?.color && colorCss[entry.color]
              )}
              data-bookmark-color={entry?.color ?? undefined}
            >
              <BookmarkIcon small filled={!!entry?.color} />
            </IconButton>
          </span>

          <Popover
            transitionDuration={0}
            open={!!bookmarkAnchor && bookmarkAnchor.entryId === entry?.id}
            anchorEl={bookmarkAnchor?.button}
            onClose={() => setBookmarkAnchor(null)}
            anchorOrigin={{ vertical: "bottom", horizontal: "center" }}
            transformOrigin={{ vertical: "top", horizontal: "center" }}
          >
            {bookmarkAnchor && entry?.id === bookmarkAnchor.entryId && (
              <div
                data-testid="bookmark-palette"
                role="dialog"
                aria-modal="true"
                aria-label="Article comment and bookmark"
                className={css.BookmarkPopover}
              >
                <ArticleComment
                  key={entry.id}
                  entryId={entry.id}
                  readOnly={isLibraryReadOnly}
                />
                <ColorSwatches
                  record="Bookmark"
                  color={entry.color ?? null}
                  onChange={changeBookmark}
                  disabled={marking || isLibraryReadOnly}
                  allowDelete={pendingDeletionEntryId === entry.id}
                />
              </div>
            )}
          </Popover>
        </>
      )}

      {onOpenInspector && (
        <IconButton
          title="Article details"
          data-testid="article-details"
          size="large"
          ref={inspectorOpener}
          aria-label="Article details"
          selected={inspectorBeside}
          {...(inspectorBeside === undefined
            ? { "aria-haspopup": "dialog", "aria-expanded": !!inspectorOpen }
            : { "aria-pressed": inspectorBeside })}
          onClick={onOpenInspector}
        >
          <InfoIcon small />
        </IconButton>
      )}
    </>
  );

  const searchOffered = embeddingStartupState !== "disabled" && !isSearchOpen;
  const viewItem = (view: HtmlReaderView, label: string, icon: ReactNode) =>
    articleView && (
      <MenuItem
        role="menuitemradio"
        aria-checked={articleView.value === view}
        selected={articleView.value === view}
        data-testid={`article-view-${view}`}
        onClick={() => {
          closeMenus();
          articleView.onChange(view);
        }}
      >
        {icon}
        {label}
      </MenuItem>
    );
  /** A toolbar button's action, as an item of the context menu. */
  const buttonItem = (
    id: string,
    label: string,
    icon: ReactNode,
    disabled: boolean,
    onChoose: () => void,
    checked?: boolean
  ) => (
    <MenuItem
      role={checked === undefined ? undefined : "menuitemcheckbox"}
      aria-checked={checked}
      selected={checked}
      data-testid={id}
      disabled={disabled}
      onClick={() => {
        closeMenus();
        onChoose();
      }}
    >
      {icon}
      {label}
    </MenuItem>
  );
  const articleContextMenu = contextMenu && (
    <Menu
      {...contextMenu.menuProps}
      className={cx(dropdownCss.Menu, dropdownCss.FitMenu, css.ContextMenu)}
      variant="menu"
      transitionDuration={animate ? "auto" : 0}
    >
      {buttonItem("back", "Back", <LeftChevron />, !canGoBack, back)}
      {buttonItem(
        "forward",
        "Forward",
        <RightChevron />,
        !canGoForward,
        forward
      )}
      {!inTrash &&
        buttonItem(
          "refresh",
          stopLoading ? "Stop Loading This Page" : "Reload This Page",
          stopLoading ? <CloseIcon /> : <RefreshIcon />,
          reloadDisabled,
          handleReload
        )}
      <Divider />
      {buttonItem(
        "original-site",
        "Show Original Site",
        <SiteIcon />,
        !url || inTrash,
        () => void handleShowOriginalSite()
      )}
      {viewItem("summary", "Summary", <SummaryIcon />)}
      {viewItem("reader", "Reader", <PageIcon />)}
      <Divider />
      {!inTrash && openInBrowserItem}
      {!inTrash && qrItem}
      {!inTrash && <Divider />}
      {!inTrash && favoriteItem}
      {!inTrash && readItem}
      {!inTrash &&
        buttonItem(
          "bookmark-toggle",
          "Article Comment and Bookmark…",
          <BookmarkIcon filled={!!entry?.color} />,
          !entry,
          openBookmark
        )}
      {onOpenInspector &&
        buttonItem(
          "article-details",
          "Article Details",
          <InfoIcon />,
          false,
          onOpenInspector,
          inspectorBeside
        )}
      {trashItem && <Divider />}
      {trashItem}
      {inTrash &&
        buttonItem(
          "restore-article",
          "Restore",
          <TrashIcon />,
          libraryReadOnly || movingArticle,
          handleRestore
        )}
      {searchOffered && <Divider />}
      {searchOffered &&
        buttonItem(
          "search",
          "Search Library…",
          <SearchIcon />,
          embeddingStartupState !== "available",
          handleSearchToggle
        )}
    </Menu>
  );

  return (
    <div
      ref={toolbarRef}
      data-article-toolbar
      className={cx(css.Toolbar, twoRows && css.TwoRows)}
    >
      <ToolbarButtonGroup className={css.History}>
        <IconButton
          title="Back"
          data-testid="back"
          size="large"
          onClick={back}
          disabled={!canGoBack}
          aria-label="Back"
        >
          <LeftChevron thin className={css.HistoryIcon} />
        </IconButton>

        <ToolbarDivider />

        <IconButton
          title="Forward"
          data-testid="forward"
          size="large"
          onClick={forward}
          disabled={!canGoForward}
          aria-label="Forward"
        >
          <RightChevron thin className={css.HistoryIcon} />
        </IconButton>
      </ToolbarButtonGroup>

      <div className={css.AddressBarContainer}>
        <div>
          <ToolbarCapsule className={css.AddressBar}>
            <IconButton
              title="Show original site"
              data-testid="original-site"
              size="large"
              onClick={handleShowOriginalSite}
              disabled={!url || inTrash}
              aria-label="Show original site"
            >
              {displayFavicon ? (
                <div className={css.Favicon}>
                  <img src={displayFavicon} alt="Show original site" />
                </div>
              ) : (
                <SiteIcon small />
              )}
            </IconButton>

            <AddressBar url={url ?? null} onNavigate={handleNavigate} />

            <AlertDialog
              open={!!restoreOffer}
              onClose={() => setRestoreOffer(null)}
            >
              <DialogTitle>Restore article?</DialogTitle>
              <DialogContent>
                This article is in Trash. Restore it and its annotations to save
                it again.
              </DialogContent>
              <DialogActions>
                <Button onClick={() => setRestoreOffer(null)}>Cancel</Button>
                <Button
                  variant="primary"
                  disabled={libraryReadOnly || movingArticle}
                  onClick={async () => {
                    if (!restoreOffer) return;
                    const restored = await changeTrashLocation(
                      restoreOffer.id,
                      false
                    );
                    if (restored) {
                      setRestoreOffer(null);
                      selectUrl(restored.url);
                    }
                  }}
                >
                  Restore
                </Button>
              </DialogActions>
            </AlertDialog>

            {actionsPlace === "address bar" && viewSelect}
            {actionsPlace === "address bar" && trashStatus}
            {reloadButton}
            {actionsPlace === "address bar" && articleActions}
            {articleLoad && <ArticleLoadProgress load={articleLoad} />}
          </ToolbarCapsule>

          <Sheet
            kind="prompt"
            open={
              embeddingStartupState !== "disabled" && favoriteDialog !== null
            }
            onClose={() => {
              if (!favoriteInFlight.current) setFavoriteDialog(null);
            }}
            aria-labelledby="article-favorite-title"
            transitionDuration={0}
            slotProps={{
              transition: { onExited: () => shareButtonRef.current?.focus() },
            }}
          >
            {favoriteDialog && (
              <form
                onSubmit={(event) => {
                  event.preventDefault();
                  void saveFavorite(
                    favoriteDialog.id,
                    favoriteDialog.selection
                  );
                }}
              >
                <DialogTitle id="article-favorite-title">
                  Add to Favorites
                </DialogTitle>
                <DialogContent>
                  <DialogForm>
                    {favoriteError && (
                      <Alert severity="error">{favoriteError}</Alert>
                    )}
                    <FavoriteDestination
                      value={favoriteDialog.selection}
                      onChange={(selection) =>
                        setFavoriteDialog({ ...favoriteDialog, selection })
                      }
                      allowNone={false}
                      autoFocus
                      disabled={savingFavorite || isLibraryReadOnly}
                    />
                  </DialogForm>
                </DialogContent>
                <DialogActions>
                  <Button
                    data-testid="cancel"
                    disabled={savingFavorite}
                    onClick={() => setFavoriteDialog(null)}
                  >
                    Cancel
                  </Button>
                  <Button
                    variant="primary"
                    data-testid="add"
                    type="submit"
                    disabled={savingFavorite || isLibraryReadOnly}
                  >
                    Add
                  </Button>
                </DialogActions>
              </form>
            )}
          </Sheet>
          <Popover
            transitionDuration={0}
            open={qrOpen && !inTrash}
            anchorEl={() => shareButtonRef.current}
            onClose={handleQrClose}
            anchorOrigin={{ vertical: "bottom", horizontal: "center" }}
            transformOrigin={{ vertical: "top", horizontal: "center" }}
          >
            {url && (
              <div className={css.QrPopover}>
                <QRCode value={url} size={160} />
              </div>
            )}
          </Popover>
        </div>
      </div>

      {embeddingStartupState !== "disabled" && (
        <Collapse in={!isSearchOpen} orientation="horizontal" timeout={0}>
          <span
            title={
              embeddingStartupState === "available"
                ? "Search library…"
                : "Search unavailable"
            }
          >
            <ToolbarCircleButton
              data-testid="search"
              onClick={handleSearchToggle}
              aria-label="Search library…"
              aria-describedby="search-opens-pane"
              disabled={embeddingStartupState !== "available"}
            >
              <SearchIcon small />
            </ToolbarCircleButton>
            <span id="search-opens-pane" className={css.VisuallyHidden}>
              Opens search pane
            </span>
          </span>
        </Collapse>
      )}

      {isIos && (
        <div className={css.CloseDrawer}>
          {/* One button, so that it keeps focus when it changes. A narrow pane's
              drawer has Close in its title bar instead. */}
          <ToolbarButtonGroup show={!!readingPane && !drawerActions}>
            {readingPane?.closeInToolbar ? (
              <IconButton
                key="place"
                size="large"
                title="Close article"
                data-testid="close-swiped-article"
                aria-label="Close article"
                onClick={() => readingPane.dismiss?.()}
              >
                <CloseIcon small />
              </IconButton>
            ) : (
              <IconButton
                key="place"
                size="large"
                title="Fullscreen"
                data-testid="article-fullscreen"
                aria-label="Fullscreen"
                onClick={() => readingPane?.openFullscreen()}
              >
                <FullscreenIcon small />
              </IconButton>
            )}
          </ToolbarButtonGroup>
        </div>
      )}

      {articleContextMenu}

      {drawerActions &&
        createPortal(
          <>
            {viewSelect}
            {trashStatus}
            {articleActions}
          </>,
          drawerActions
        )}

      {actionsPlace === "row" && (
        <ToolbarCapsule
          className={css.ArticleActions}
          data-testid="article-actions"
        >
          {viewSelect}
          <div className={css.ArticleActionsEnd}>
            {trashStatus}
            {articleActions}
          </div>
        </ToolbarCapsule>
      )}
    </div>
  );
}
