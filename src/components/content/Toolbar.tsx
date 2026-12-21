import {
  ArrowBack,
  ArrowForward,
  ArticleOutlined,
  Bookmark,
  Circle,
  CircleOutlined,
  DeleteOutlined,
  InfoOutlined,
  IosShare,
  Language,
  OpenInNew,
  PushPin,
  PushPinOutlined,
  QrCode2,
  Refresh,
  Search,
  ShortText,
} from "@mui/icons-material";
import {
  Alert,
  Button,
  Collapse,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  IconButton,
  LinearProgress,
  Menu,
  MenuItem,
  Popover,
  TextField,
  Tooltip,
} from "@mui/material";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import QRCode from "react-qr-code";
import colorCss from "../../colors.module.css";
import useAbortController from "../../hooks/useAbortController";
import { useArticles } from "../../hooks/useArticles";
import { useBookmarks } from "../../hooks/useBookmarks";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import useEntries from "../../hooks/useEntries";
import { useErrorSink } from "../../hooks/useErrorSink";
import { subscribe, useEvents } from "../../hooks/useEvents";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import useRouter from "../../hooks/useRouter";
import { errorMessage } from "../../platform/errors";
import { announceArticleMoved, onArticleMoved } from "../../events/trash";
import { usePlatform } from "../../platform/Platform";
import { usePins } from "../../providers/PinsContext";
import ShortcutDestination, {
  shortcutPlacement,
  topLevel,
} from "../dialogs/ShortcutDestination";
import { isArticle, type Entry, type HtmlReaderView } from "../../types";
import FaviconLoadError from "../../utils/FaviconLoadError";
import { isLocalFaviconReference } from "../../utils/isLocalFaviconReference";
import { AddressBar } from "../AddressBar";
import { ArticleComment } from "./ArticleComment";
import { ColorSwatches } from "./ColorSwatches";
import cx from "../../utils/cx";
import css from "./Toolbar.module.css";

interface ToolbarProps {
  reload: (() => void) | null;
  reloading?: boolean;
  inspectorOpener?: RefObject<HTMLButtonElement | null>;
  onOpenInspector?: () => void;
  inspectorOpen?: boolean;
  articleView?: {
    value: HtmlReaderView;
    onChange: (view: HtmlReaderView) => void;
  };
}

export function Toolbar({
  reload,
  reloading = false,
  inspectorOpener,
  onOpenInspector,
  inspectorOpen,
  articleView,
}: ToolbarProps) {
  const platform = usePlatform();
  const { pins, setPin } = usePins();
  const libraryReadOnly = useLibraryReadOnly();
  const [movingArticle, setMovingArticle] = useState(false);
  const [restoreOffer, setRestoreOffer] = useState<Entry | null>(null);
  const [pinning, setPinning] = useState(false);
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
    removeBookmark,
    loading: marking,
    error: markingError,
  } = useBookmarks(abortControllerRef);
  const [bookmarkAnchor, setBookmarkAnchor] = useState<{
    button: HTMLButtonElement;
    entryId: string;
  } | null>(null);
  const { markEntryRead, markEntryUnread } = useEntries(abortControllerRef);
  const { onBookmarkChanged, onUnreadChanged, onFaviconChanged } = useEvents();
  const { loadArticleByUrl, loading } = useArticles(abortControllerRef);

  const { url, entryId } = state;
  const [pendingRemovalEntryId, setPendingRemovalEntryId] = useState<string>();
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
    setPendingRemovalEntryId(undefined);
    setFavicon(null);
  }

  const entry = useMemo(
    () =>
      latestEntry && latestEntry.id === entryId
        ? {
            ...latestEntry,
            isPinned: pins.some(
              (pin) => pin.type === "entry" && pin.id === entryId
            ),
          }
        : null,
    [latestEntry, entryId, pins]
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
  const storedFavicon = isArticle(entry) ? entry.favicon : undefined;
  const isLocalFaviconRef = isLocalFaviconReference(storedFavicon);
  const displayFavicon =
    isLocalFaviconRef && favicon && favicon.reference === storedFavicon
      ? favicon.data
      : null;

  const shareButtonRef = useRef<HTMLButtonElement>(null);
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
  const [qrOpen, setQrOpen] = useState(false);
  const [pinDialog, setPinDialog] = useState<{
    id: string;
    selection: string;
  } | null>(null);
  const pinInFlight = useRef(false);
  const [pinError, setPinError] = useState<string>();

  const handleSearchToggle = useCallback(() => {
    if (isSearchOpen) clearSearch();
    else invokeSearch("");
  }, [isSearchOpen, invokeSearch, clearSearch]);

  const changeBookmark = useCallback(
    async (color: string | null) => {
      if (!entry || marking || isLibraryReadOnly) return;
      const updated =
        color === null
          ? await removeBookmark(entry)
          : await addBookmark(entry, color);
      if (updated) {
        setLatestEntry((current) =>
          current?.id === updated.entry.id ? updated.entry : current
        );
        setPendingRemovalEntryId(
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
      removeBookmark,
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

  const savePin = useCallback(
    async (id: string, selection?: string) => {
      if (isLibraryReadOnly || pinInFlight.current) return;
      pinInFlight.current = true;
      setPinning(true);
      setPinError(undefined);
      try {
        const target = { type: "entry", id } as const;
        if (selection === undefined) await setPin(target, false);
        else await setPin(target, true, shortcutPlacement(selection, false));
        setPinDialog(null);
      } catch (error) {
        if (selection !== undefined) setPinError(errorMessage(error));
        pushError(error);
      } finally {
        pinInFlight.current = false;
        setPinning(false);
      }
    },
    [isLibraryReadOnly, setPin, pushError]
  );

  useEffect(
    () =>
      subscribe(() =>
        platform.onEntryPinChanged((updated) => {
          if (updated.id === entryId) setLatestEntry(updated);
        })
      ),
    [entryId, platform]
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
    await loadArticleByUrl(url, true);
  }, [url, loadArticleByUrl]);

  const handleOpenInBrowser = useCallback(() => {
    if (!url) return;
    setShareAnchor(null);
    platform.openUrl(url);
  }, [platform, url]);

  const handleQrOpen = useCallback(() => {
    setShareAnchor(null);
    setQrOpen(true);
  }, []);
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

  // The favicon is fetched inside the article loader at ingestion and stored
  // in the library, so displaying it makes no network request from this
  // privileged window. The bytes come back over IPC.
  useEffect(() => {
    if (!entry || !storedFavicon) return;
    const reportFailure = () =>
      pushError(new FaviconLoadError(entry.url, true));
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
            isPinned: current?.isPinned ?? entry.isPinned,
          }));
      }),
    [onBookmarkChanged, entryId]
  );
  useEffect(
    () =>
      onFaviconChanged((article) => {
        if (article.id === entryId) setLatestEntry(article);
      }),
    [onFaviconChanged, entryId]
  );
  useEffect(
    () =>
      onUnreadChanged((entries) => {
        const entry = entries.find((entry) => entry.id === entryId);
        if (entry)
          setLatestEntry((current) => ({
            ...entry,
            isPinned: current?.isPinned ?? entry.isPinned,
          }));
      }),
    [onUnreadChanged, entryId]
  );

  const articleViewLabel =
    articleView?.value === "reader" ? "Reader" : "Summary";

  return (
    <div className={css.Toolbar}>
      <div className={css.History}>
        <Tooltip title="Back">
          <IconButton
            data-testid="back"
            size="small"
            onClick={back}
            disabled={!canGoBack}
            aria-label="Back"
          >
            <ArrowBack fontSize="small" />
          </IconButton>
        </Tooltip>

        <Tooltip title="Forward">
          <IconButton
            data-testid="forward"
            size="small"
            onClick={forward}
            disabled={!canGoForward}
            aria-label="Forward"
          >
            <ArrowForward fontSize="small" />
          </IconButton>
        </Tooltip>
      </div>

      <div className={css.AddressBarContainer}>
        <div>
          <div className={css.AddressBar}>
            <Tooltip title="Show Original Site">
              <IconButton
                data-testid="original-site"
                size="small"
                onClick={handleShowOriginalSite}
                disabled={!url || inTrash}
                aria-label="Show Original Site"
              >
                {displayFavicon ? (
                  <div className={css.Favicon}>
                    <img
                      src={displayFavicon}
                      alt="Show original site"
                      style={{
                        width: "1rem",
                        height: "1rem",
                        margin: "0 0.125rem",
                      }}
                    />
                  </div>
                ) : (
                  <Language fontSize="small" />
                )}
              </IconButton>
            </Tooltip>

            <AddressBar url={url ?? null} onNavigate={handleNavigate} />

            <Dialog open={!!restoreOffer} onClose={() => setRestoreOffer(null)}>
              <DialogTitle>Restore article?</DialogTitle>
              <DialogContent>
                This article is in Trash. Restore it and its annotations to save
                it again.
              </DialogContent>
              <DialogActions>
                <Button onClick={() => setRestoreOffer(null)}>Cancel</Button>
                <Button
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
            </Dialog>

            <div className={css.ReloadAndView}>
              {articleView && (
                <TextField
                  select
                  size="small"
                  variant="standard"
                  className={css.ArticleView}
                  name="article-view"
                  data-testid="article-view"
                  value={articleView.value}
                  slotProps={{
                    input: { disableUnderline: true },
                    select: {
                      SelectDisplayProps: {
                        "aria-label": `Article view, ${articleViewLabel}`,
                      },
                      renderValue: (value) => (
                        <>
                          {value === "reader" ? (
                            <ArticleOutlined className={css.ArticleViewIcon} />
                          ) : (
                            <ShortText className={css.ArticleViewIcon} />
                          )}
                          <span className={css.ArticleViewLabel}>
                            {articleViewLabel}
                          </span>
                        </>
                      ),
                    },
                  }}
                  onChange={(event) => {
                    const view = event.target.value;
                    if (view === "summary" || view === "reader") {
                      articleView.onChange(view);
                    }
                  }}
                >
                  <MenuItem value="summary">Summary</MenuItem>
                  <MenuItem value="reader">Reader</MenuItem>
                </TextField>
              )}
              {inTrash && entry && (
                <>
                  <span role="status" className={css.TrashStatus}>
                    In Trash
                  </span>
                  <Button
                    size="small"
                    ref={restoreButtonRef}
                    data-testid="restore-article"
                    disabled={libraryReadOnly || movingArticle}
                    onClick={() => void changeTrashLocation(entry.id, false)}
                  >
                    Restore
                  </Button>
                </>
              )}
              {!inTrash && (
                <>
                  <Tooltip
                    title={
                      isLibraryReadOnly
                        ? "This library is read-only"
                        : reloading
                          ? "Reload in progress..."
                          : "Refresh"
                    }
                  >
                    <span>
                      <IconButton
                        data-testid="refresh"
                        size="small"
                        onClick={reloading ? undefined : (reload ?? undefined)}
                        disabled={!reload || isLibraryReadOnly}
                        title={reloading ? "Reload in progress..." : "Refresh"}
                        aria-label={
                          reloading ? "Reload in progress..." : "Refresh"
                        }
                      >
                        <Refresh
                          fontSize="small"
                          className={
                            reloading ? css.ReloadIconBusy : css.ReloadIcon
                          }
                        />
                      </IconButton>
                    </span>
                  </Tooltip>
                  <span role="status" className={css.ScreenReaderOnly}>
                    {reloading ? "Reload in progress..." : ""}
                  </span>
                </>
              )}
            </div>

            {!inTrash && (
              <>
                <Tooltip title="Share">
                  <IconButton
                    data-testid="share"
                    ref={shareButtonRef}
                    size="small"
                    onClick={(event) => setShareAnchor(event.currentTarget)}
                    disabled={!url}
                    aria-label="Share"
                    aria-haspopup="menu"
                    aria-expanded={!!shareAnchor}
                    aria-controls={
                      shareAnchor ? "toolbar-share-menu" : undefined
                    }
                  >
                    <IosShare fontSize="small" />
                  </IconButton>
                </Tooltip>
                <Menu
                  id="toolbar-share-menu"
                  anchorEl={shareAnchor}
                  open={!!shareAnchor}
                  onClose={() => setShareAnchor(null)}
                  transitionDuration={0}
                  slotProps={{ list: { "aria-label": "Share" } }}
                >
                  <MenuItem
                    data-testid="open-browser"
                    onClick={handleOpenInBrowser}
                  >
                    <OpenInNew fontSize="small" sx={{ mr: 1 }} />
                    Open in default browser
                  </MenuItem>
                  <MenuItem data-testid="show-qr" onClick={handleQrOpen}>
                    <QrCode2 fontSize="small" sx={{ mr: 1 }} />
                    Show QR code
                  </MenuItem>
                  <Divider />
                  {entry && !inTrash && (
                    <MenuItem
                      data-testid="move-article-to-trash"
                      disabled={libraryReadOnly || movingArticle}
                      onClick={async () => {
                        setShareAnchor(null);
                        focusRestoreAfterMove.current = true;
                        const moved = await changeTrashLocation(entry.id, true);
                        if (!moved) focusRestoreAfterMove.current = false;
                      }}
                    >
                      <DeleteOutlined fontSize="small" sx={{ mr: 1 }} />
                      Move to Trash
                    </MenuItem>
                  )}
                  {embeddingStartupState !== "disabled" && (
                    <MenuItem
                      data-testid="pin-toggle"
                      disabled={!entry || isLibraryReadOnly || pinning}
                      onClick={() => {
                        setShareAnchor(null);
                        if (!entry) return;
                        if (entry.isPinned) void savePin(entry.id);
                        else {
                          setPinError(undefined);
                          setPinDialog({ id: entry.id, selection: topLevel });
                        }
                      }}
                    >
                      {entry?.isPinned ? (
                        <PushPin
                          fontSize="small"
                          color="primary"
                          sx={{ mr: 1 }}
                        />
                      ) : (
                        <PushPinOutlined fontSize="small" sx={{ mr: 1 }} />
                      )}
                      {entry?.isPinned
                        ? "Remove from Favorites"
                        : "Add to Favorites"}
                    </MenuItem>
                  )}
                  <MenuItem
                    data-testid="toggle-read"
                    disabled={!entry || isLibraryReadOnly}
                    title={
                      isLibraryReadOnly
                        ? "This library is read-only"
                        : undefined
                    }
                    onClick={() => {
                      setShareAnchor(null);
                      void toggleRead();
                    }}
                  >
                    {entry?.isUnread ? (
                      <Circle fontSize="small" color="primary" sx={{ mr: 1 }} />
                    ) : (
                      <CircleOutlined fontSize="small" sx={{ mr: 1 }} />
                    )}
                    {entry?.isUnread ? "Mark as read" : "Mark as unread"}
                  </MenuItem>
                </Menu>

                <Tooltip title="Article comment and bookmark">
                  <span>
                    <IconButton
                      data-testid="bookmark-toggle"
                      size="small"
                      onClick={(event) => {
                        if (!entry) return;
                        event.currentTarget.focus({ preventScroll: true });
                        setBookmarkAnchor({
                          button: event.currentTarget,
                          entryId: entry.id,
                        });
                      }}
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
                      <Bookmark
                        fontSize="small"
                        className={
                          entry?.color ? colorCss[entry.color] : undefined
                        }
                        style={
                          entry?.color
                            ? { color: "var(--color-icon)" }
                            : undefined
                        }
                      />
                    </IconButton>
                  </span>
                </Tooltip>
                <Popover
                  transitionDuration={0}
                  open={
                    !!bookmarkAnchor && bookmarkAnchor.entryId === entry?.id
                  }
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
                        color={entry.color ?? null}
                        onChange={changeBookmark}
                        disabled={marking || isLibraryReadOnly}
                        allowRemove={pendingRemovalEntryId === entry.id}
                      />
                    </div>
                  )}
                </Popover>
              </>
            )}

            {onOpenInspector && !inTrash && (
              <Tooltip title="Show article details">
                <IconButton
                  data-testid="article-details"
                  size="small"
                  ref={inspectorOpener}
                  aria-label="Show article details"
                  aria-haspopup="dialog"
                  aria-expanded={!!inspectorOpen}
                  onClick={onOpenInspector}
                >
                  <InfoOutlined fontSize="small" />
                </IconButton>
              </Tooltip>
            )}
          </div>

          <Dialog
            open={embeddingStartupState !== "disabled" && pinDialog !== null}
            onClose={() => {
              if (!pinInFlight.current) setPinDialog(null);
            }}
            fullWidth
            maxWidth="xs"
            aria-labelledby="article-shortcut-title"
            transitionDuration={0}
            slotProps={{
              transition: { onExited: () => shareButtonRef.current?.focus() },
            }}
          >
            {pinDialog && (
              <form
                onSubmit={(event) => {
                  event.preventDefault();
                  void savePin(pinDialog.id, pinDialog.selection);
                }}
              >
                <DialogTitle id="article-shortcut-title">
                  Add to Favorites
                </DialogTitle>
                <DialogContent>
                  {pinError && <Alert severity="error">{pinError}</Alert>}
                  <ShortcutDestination
                    value={pinDialog.selection}
                    onChange={(selection) =>
                      setPinDialog({ ...pinDialog, selection })
                    }
                    allowNone={false}
                    autoFocus
                    disabled={pinning || isLibraryReadOnly}
                  />
                </DialogContent>
                <DialogActions>
                  <Button
                    data-testid="cancel"
                    disabled={pinning}
                    onClick={() => setPinDialog(null)}
                  >
                    Cancel
                  </Button>
                  <Button
                    data-testid="add"
                    type="submit"
                    disabled={pinning || isLibraryReadOnly}
                  >
                    Add
                  </Button>
                </DialogActions>
              </form>
            )}
          </Dialog>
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

        <Collapse in={loading} unmountOnExit>
          <LinearProgress />
        </Collapse>
      </div>

      {embeddingStartupState !== "disabled" && (
        <Collapse in={!isSearchOpen} orientation="horizontal" timeout={0}>
          <Tooltip
            title={
              embeddingStartupState === "available"
                ? "Search library…"
                : "Search unavailable"
            }
          >
            <span>
              <IconButton
                data-testid="search"
                className={css.SearchButton}
                size="small"
                onClick={handleSearchToggle}
                aria-label="Search library…"
                aria-describedby="search-opens-pane"
                disabled={embeddingStartupState !== "available"}
              >
                <Search fontSize="small" />
              </IconButton>
              <span id="search-opens-pane" className={css.VisuallyHidden}>
                Opens search pane
              </span>
            </span>
          </Tooltip>
        </Collapse>
      )}
    </div>
  );
}
