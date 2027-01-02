import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { getLayoutWidth } from "../../utils/layoutWidth";
import { CloseIcon } from "../icons/CloseIcon";
import { Drawer, Typography, useMediaQuery } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import {
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type RefObject,
} from "react";
import useAbortController from "../../hooks/useAbortController";
import { useSwipe, type SwipeDirection } from "../../hooks/useSwipe";
import { useAppearance } from "../../hooks/useAppearance";
import { useArticleLoads } from "../../hooks/useArticleLoads";
import { useContentLoader } from "../../hooks/useContentLoader";
import { useReadingPane } from "../../providers/ReadingPaneContext";
import useRouter from "../../hooks/useRouter";
import { useHistoryNavigation } from "../../providers/HistoryNavigationContext";
import cx from "../../utils/cx";
import Logger from "../../utils/Logger";
import ArticleReader, { type ArticleReaderHandle } from "./ArticleReader";
import css from "./EntityView.module.css";
import { PdfReader } from "./PdfReader";
import {
  Inspector,
  type InspectorView,
  type InspectorTarget,
} from "./Inspector";
import { useEvents } from "../../hooks/useEvents";
import { onArticleMoved } from "../../events/trash";
import type { Annotation, HtmlReaderView } from "../../types";
import FeedsContext from "../../providers/FeedsContext";
import { Toolbar } from "./Toolbar";
import { useRowContextMenu } from "../sidebar/useRowContextMenu";

type EntityViewProps = {
  className?: string;
  searchPanelRef?: RefObject<HTMLDivElement | null>;
  /** Whether Search is open inline, over the end of the reading pane. */
  searchBeside?: boolean;
};

const logger = Logger.getLogger("EntityView");

/**
 * Keeps the system's Back and Reload menu from opening in the Inspector. Text
 * fields and selected text keep the system's menu.
 */
function preventSystemMenu(event: MouseEvent) {
  const target = event.target as Element;
  const selection = getSelection();
  if (
    target.closest("input, textarea") ||
    (selection?.type === "Range" && selection.containsNode(target, true))
  )
    return;
  event.preventDefault();
}

/** How long an article can take to open before the pane says that it is loading. */
const LOADING_DELAY_MS = 300;

/** Stays empty at first, so that an article that opens at once does not flicker. */
function LoadingStatus() {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), LOADING_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);
  return (
    <div role="status" className={css.Placeholder}>
      {slow && "Loading…"}
    </div>
  );
}

export function EntityView({
  className,
  searchPanelRef,
  searchBeside = false,
}: EntityViewProps) {
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { state, selectCollection, replaceArticleView } = useRouter();
  const savedHistory = useHistoryNavigation();
  const historyEnabled = savedHistory?.enabled;
  const rememberOpened = savedHistory?.opened;
  const latestHistoryState = useRef(state);
  latestHistoryState.current = state;
  const recordedOpening = useRef<number | undefined>(undefined);
  const { openingRevision, localHistoryReplay } = state;
  const onArticleOpened = useCallback(
    (id: string, shownView?: HtmlReaderView) => {
      if (
        openingRevision === undefined ||
        recordedOpening.current === openingRevision
      )
        return;
      if (latestHistoryState.current.openingRevision !== openingRevision)
        return;
      recordedOpening.current = openingRevision;
      if (!historyEnabled) return;
      rememberOpened?.(latestHistoryState.current, id, shownView);
    },
    [openingRevision, historyEnabled, rememberOpened]
  );
  const {
    htmlReaderView: globalView,
    htmlReaderViewReady,
    showInspector,
    setShowInspector,
  } = useAppearance();
  const {
    entryId,
    annotationId,
    url,
    mimeType,
    openingFeedId,
    savedArticleOnly,
    articleView,
  } = state;
  const feeds = useContext(FeedsContext);
  const feedView = feeds?.feeds.find(
    (feed) => feed.id === openingFeedId
  )?.articleView;
  const defaultView = feedView ?? globalView;
  const defaultViewReady =
    (!openingFeedId || !feeds || feeds.hasLoaded) &&
    (feedView !== undefined || htmlReaderViewReady);
  const target = url ?? entryId;
  // The default this opening recorded. The open article keeps following its
  // default until the user switches views.
  const [recordedDefault, setRecordedDefault] = useState<{
    target: string | undefined;
    openingRevision: number | undefined;
    view: HtmlReaderView;
  }>();
  if (
    recordedDefault &&
    (recordedDefault.target !== target ||
      recordedDefault.openingRevision !== openingRevision)
  )
    setRecordedDefault(undefined);
  const followsDefault =
    articleView === undefined ||
    (recordedDefault?.target === target &&
      recordedDefault?.openingRevision === openingRevision &&
      recordedDefault?.view === articleView);
  const htmlReaderView = followsDefault ? defaultView : articleView;
  const switchView = (view: HtmlReaderView) => {
    setRecordedDefault(undefined);
    replaceArticleView(view);
  };
  const switchViewRef = useRef(switchView);
  switchViewRef.current = switchView;
  // The view is settled, so it can be recorded and can start a download.
  const viewSettled = !followsDefault || defaultViewReady;
  const viewReady = viewSettled || (!!savedArticleOnly && htmlReaderViewReady);

  const currentRouteTarget = useRef({ entryId, annotationId });
  currentRouteTarget.current = { entryId, annotationId };

  const containerRef = useRef<HTMLDivElement>(null);
  const inspectorOpener = useRef<HTMLButtonElement>(null);
  const restoreInspectorFocus = useRef(false);
  const inspectorReturnFocus = useRef<HTMLElement | null>(null);
  const inspectorPanel = useRef<HTMLElement>(null);
  const [narrow, setNarrow] = useState(false);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const [inspectorView, setInspectorView] = useState<InspectorView>("related");
  const [annotationInspectorView, setAnnotationInspectorView] =
    useState<InspectorView>("related");
  const [drawerTarget, setDrawerTarget] = useState<InspectorTarget | null>(
    entryId ? { entryId, annotationId } : null
  );
  const [routeTarget, setRouteTarget] = useState({ entryId, annotationId });
  if (
    routeTarget.entryId !== entryId ||
    routeTarget.annotationId !== annotationId
  ) {
    setRouteTarget({ entryId, annotationId });
    setDrawerTarget(entryId ? { entryId, annotationId } : null);
  }
  const { onAnnotationReplaced, onAnnotationDeleted } = useEvents();
  useEffect(
    () =>
      onAnnotationReplaced(({ oldId, entity }) => {
        setDrawerTarget((current) =>
          current?.annotationId === oldId
            ? { ...current, annotationId: entity.id }
            : current
        );
      }),
    [onAnnotationReplaced]
  );
  useEffect(
    () =>
      onAnnotationDeleted((id) => {
        setDrawerTarget((current) =>
          current?.annotationId === id ? { entryId: current.entryId } : current
        );
      }),
    [onAnnotationDeleted]
  );

  useEffect(() => {
    if (inspectorOpen || !restoreInspectorFocus.current) return;
    restoreInspectorFocus.current = false;
    // Restore the tooltip opener when it survives; otherwise use the reader.
    if (inspectorReturnFocus.current?.isConnected)
      inspectorReturnFocus.current.focus();
    else containerRef.current?.querySelector("iframe")?.focus();
  }, [inspectorOpen]);
  const readingPane = useReadingPane();
  const showTagsInSidebar = readingPane?.showTagsInSidebar;
  const handleShowTags =
    showTagsInSidebar &&
    (() => {
      if (inspectorOpen) {
        closeInspector();
        restoreInspectorFocus.current = false;
      }
      showTagsInSidebar();
    });
  const closeInspector = () => {
    if (drawerTarget?.annotationId)
      setDrawerTarget({ entryId: drawerTarget.entryId });
    restoreInspectorFocus.current = true;
    setInspectorOpen(false);
  };
  // An article that moves to Trash while its Inspector drawer is open closes it.
  const closeInspectorOnTrash = useRef(closeInspector);
  closeInspectorOnTrash.current = closeInspector;
  useEffect(
    () =>
      inspectorOpen
        ? onArticleMoved((article) => {
            if (
              article.isTrashed &&
              article.id === currentRouteTarget.current.entryId
            )
              closeInspectorOnTrash.current();
          })
        : undefined,
    [inspectorOpen]
  );
  const openAnnotationInspector = useCallback(
    (
      annotation: Pick<Annotation, "id" | "reference">,
      opener?: HTMLElement
    ) => {
      if (
        annotation.reference !== entryId ||
        currentRouteTarget.current.entryId !== entryId ||
        currentRouteTarget.current.annotationId !== annotationId
      )
        return;
      inspectorReturnFocus.current =
        opener ?? containerRef.current?.querySelector("iframe") ?? null;
      setDrawerTarget({
        entryId: annotation.reference,
        annotationId: annotation.id,
      });
      setInspectorOpen(true);
    },
    [entryId, annotationId]
  );
  useEffect(() => {
    const element = containerRef.current;
    if (!element) return;
    const measure: ResizeObserverCallback = (entries) => {
      // Include Search’s current width so its animation does not flip
      // the responsive breakpoint halfway through the transition.
      const searchWidth =
        searchPanelRef?.current?.getBoundingClientRect().width ?? 0;
      const rootSize = parseFloat(
        getComputedStyle(document.documentElement).fontSize
      );
      const width =
        entries.find((entry) => entry.target === element)?.contentRect.width ??
        element.getBoundingClientRect().width;
      setNarrow(
        width + searchWidth <
          getLayoutWidth(element, "--inspector-inline-min") * rootSize
      );
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    observer.observe(document.documentElement);
    return () => observer.disconnect();
  }, [searchPanelRef]);
  useEffect(() => {
    if (indexing) return;
    setInspectorOpen(false);
    setDrawerTarget(null);
  }, [indexing]);
  const inspectorHidden = narrow || !showInspector;
  const useInspectorDrawer = narrow || !!drawerTarget?.annotationId;
  useEffect(() => {
    if (!useInspectorDrawer && inspectorOpen) {
      setInspectorOpen(false);
      requestAnimationFrame(() =>
        (inspectorHidden
          ? inspectorOpener.current
          : inspectorPanel.current?.querySelector<HTMLElement>(
              '[aria-selected="true"]'
            )
        )?.focus()
      );
    }
  }, [useInspectorDrawer, inspectorOpen, inspectorHidden]);

  const [abort, abortControllerRef] = useAbortController();
  const { articleLoad, trackLoad } = useArticleLoads(
    savedArticleOnly ? entryId : url
  );
  // Resolves a bare URL (link / URL bar) into a presentation and writes the
  // result back onto the route. Returns the inline-PDF blob URL, and the URL
  // (if any) whose downloaded content was rejected.
  const { pdfBlobUrl, blockedUrl, savedArticle, unsavedArticle, resolve } =
    useContentLoader(abortControllerRef, trackLoad, onArticleOpened);

  // Resolve each selected URL before mounting the HTML reader: even a saved
  // feed entry may need ingestion, or may have a persisted PDF representation.
  // Route classification changes must not restart that same resolution.
  const selectedEntryRef = useRef<
    { id: string; reference?: string | null } | undefined
  >(undefined);
  selectedEntryRef.current = entryId
    ? { id: entryId, reference: state.entryResourceReference }
    : undefined;
  const resolveRef = useRef(resolve);
  useEffect(() => {
    resolveRef.current = resolve;
  }, [resolve]);
  const [resolvedUrl, setResolvedUrl] = useState<string | null>(null);
  const completedLookup = useRef<{ url: string; revision?: number } | null>(
    null
  );
  // The lookup that ended without a body, which switching to Reader downloads.
  const missingBody = useRef<{ url: string; revision?: number } | null>(null);
  // The article is being opened, which can download its page.
  const [opening, setOpening] = useState(false);
  // The opening that the user stopped. Reload starts it again.
  const [stoppedOpening, setStoppedOpening] = useState<{
    target: string;
    revision?: number;
  } | null>(null);
  const [openingAttempt, setOpeningAttempt] = useState(0);
  useEffect(() => {
    if (!viewReady || savedArticleOnly) return;
    if (
      completedLookup.current?.url === url &&
      completedLookup.current?.revision === openingRevision
    )
      return;
    completedLookup.current = null;
    abort();
    if (!url) return;
    // Show progress during the download, then mount the reader on its result.
    if (
      htmlReaderView === "reader" &&
      missingBody.current?.url === url &&
      missingBody.current?.revision === openingRevision
    )
      setResolvedUrl(null);
    setOpening(true);
    setStoppedOpening(null);
    const signal = abortControllerRef.current.signal;
    void resolveRef
      .current(
        url,
        false,
        htmlReaderView === "reader",
        undefined,
        selectedEntryRef.current
      )
      .then((result) => {
        if (signal.aborted) return;
        if (result === true)
          completedLookup.current = { url, revision: openingRevision };
        missingBody.current =
          result === true ? null : { url, revision: openingRevision };
        // Reader takes over the opening, so keep showing progress until it ends.
        if (result === "no-summary") {
          switchViewRef.current("reader");
          return;
        }
        setResolvedUrl(url);
        setOpening(false);
      });
    return () => {
      setOpening(false);
      abort();
    };
  }, [
    url,
    openingAttempt,
    openingRevision,
    htmlReaderView,
    viewReady,
    savedArticleOnly,
    abort,
    abortControllerRef,
  ]);

  const [savedResolution, setSavedResolution] = useState<{
    revision: number | undefined;
    id: string;
    available: boolean;
  }>();
  const downloadsSaved = htmlReaderView === "reader" && viewSettled;
  const completedSaved = useRef<{ id: string; revision?: number } | null>(null);
  useEffect(() => {
    if (!savedArticleOnly || !entryId) return;
    if (
      completedSaved.current?.id === entryId &&
      completedSaved.current?.revision === openingRevision
    )
      return;
    completedSaved.current = null;
    abort();
    const { signal } = abortControllerRef.current;
    if (downloadsSaved) setSavedResolution(undefined);
    setOpening(true);
    setStoppedOpening(null);
    void resolveRef
      .current("", false, downloadsSaved, entryId)
      .then((result) => {
        if (signal.aborted) return;
        if (result === true)
          completedSaved.current = { id: entryId, revision: openingRevision };
        setSavedResolution({
          revision: openingRevision,
          id: entryId,
          available: result !== false,
        });
        setOpening(false);
      });
    return () => {
      setOpening(false);
      abort();
    };
  }, [
    abort,
    openingAttempt,
    abortControllerRef,
    downloadsSaved,
    entryId,
    openingRevision,
    savedArticleOnly,
  ]);
  const savedResult =
    savedArticleOnly &&
    savedResolution?.id === entryId &&
    savedResolution?.revision === openingRevision
      ? savedResolution
      : undefined;

  const contextMenu = useRowContextMenu();
  const [readerRevision, setReaderRevision] = useState(0);
  const articleReaderRef = useRef<ArticleReaderHandle>(null);

  const [reloading, setReloading] = useState(false);
  const reloadAttempt = useRef<symbol | null>(null);
  useEffect(() => {
    reloadAttempt.current = null;
    setReloading(false);
    return () => {
      reloadAttempt.current = null;
    };
  }, [url, entryId]);

  const openingTarget = savedArticleOnly ? entryId : url;
  const openingStopped =
    !!stoppedOpening &&
    stoppedOpening.target === openingTarget &&
    stoppedOpening.revision === openingRevision;

  const handleReload = useCallback(async () => {
    if (openingStopped) {
      // Nothing is open to keep on screen, so open the article again.
      setResolvedUrl(null);
      setOpeningAttempt((attempt) => attempt + 1);
      return;
    }
    if (reloadAttempt.current) return;
    const attempt = Symbol();
    reloadAttempt.current = attempt;
    setReloading(true);
    try {
      logger.debug("handleReload", entryId, url, articleReaderRef.current);
      if (url) {
        abort();
        const signal = abortControllerRef.current.signal;
        const succeeded = await resolve(url, true);
        if (succeeded && !signal.aborted && reloadAttempt.current === attempt) {
          completedLookup.current = { url, revision: openingRevision };
          setReaderRevision((value) => value + 1);
        }
      } else await articleReaderRef.current?.reload();
    } finally {
      if (reloadAttempt.current === attempt) {
        reloadAttempt.current = null;
        setReloading(false);
      }
    }
  }, [
    entryId,
    url,
    abort,
    resolve,
    abortControllerRef,
    openingRevision,
    openingStopped,
  ]);

  const handleStopReload = useCallback(() => {
    reloadAttempt.current = null;
    setReloading(false);
    abort();
  }, [abort]);

  const handleStopOpening = useCallback(() => {
    if (!openingTarget) return;
    abort();
    setOpening(false);
    setStoppedOpening({ target: openingTarget, revision: openingRevision });
    // Show what is saved, as after a download that failed.
    if (savedArticleOnly)
      setSavedResolution({
        revision: openingRevision,
        id: openingTarget,
        available: true,
      });
    else {
      missingBody.current = { url: openingTarget, revision: openingRevision };
      setResolvedUrl(openingTarget);
    }
  }, [abort, openingRevision, openingTarget, savedArticleOnly]);

  // Reading a saved article ends at once, so only a download offers Stop.
  const downloading = !!articleLoad && !articleLoad.ended;
  const stopLoading =
    reloading && url
      ? handleStopReload
      : opening && downloading
        ? handleStopOpening
        : null;

  // The current URL's downloaded content was rejected.
  const blocked = !!url && blockedUrl === url;
  // Wait for the saved setting, so that a hidden Inspector never shows at launch.
  const hasInspector =
    indexing && !!entryId && !blocked && showInspector !== undefined;
  const openInspector = () => {
    if (!narrow) return setShowInspector(true);
    inspectorReturnFocus.current = inspectorOpener.current;
    setInspectorOpen(true);
  };
  const swipeArticle = (direction: SwipeDirection) => {
    if (direction === "right") readingPane?.dismiss?.();
    else if (hasInspector) openInspector();
  };
  const swipe = useSwipe((direction, target) => {
    if (!inspectorPanel.current?.contains(target)) swipeArticle(direction);
    else if (direction === "right") setShowInspector(false);
  });
  const swipeDrawer = useSwipe((direction) => {
    if (direction === "right") closeInspector();
  });
  const isPdf = mimeType === "application/pdf" && (!!url || savedArticleOnly);
  // Wait for local lookup or ingestion before mounting a content reader.
  const isResolving = !savedArticleOnly && !!url && resolvedUrl !== url;

  // Record the view each article opens in, so Back and Forward restore it after
  // a default changes. An entry saved without a view keeps using the default.
  const recordsDefault =
    !!target &&
    followsDefault &&
    viewSettled &&
    articleView !== defaultView &&
    !(localHistoryReplay && articleView === undefined) &&
    !isResolving &&
    !(savedArticleOnly && !savedResult) &&
    !isPdf &&
    !pdfBlobUrl &&
    !blocked;
  useEffect(() => {
    if (!recordsDefault) return;
    setRecordedDefault((current) =>
      current?.view === defaultView
        ? current
        : { target, openingRevision, view: defaultView }
    );
    replaceArticleView(defaultView);
  }, [
    recordsDefault,
    target,
    openingRevision,
    defaultView,
    replaceArticleView,
  ]);

  return (
    <div ref={containerRef} className={cx(className, css.LayoutContainer)}>
      <div className={css.Layout} {...swipe}>
        <Toolbar
          reload={entryId || url ? handleReload : null}
          stopLoading={stopLoading}
          reloading={reloading}
          articleLoad={articleLoad}
          trackLoad={trackLoad}
          inspectorOpener={inspectorOpener}
          onOpenInspector={
            hasInspector
              ? () => {
                  if (!narrow && showInspector) setShowInspector(false);
                  else openInspector();
                }
              : undefined
          }
          inspectorBeside={narrow ? undefined : showInspector}
          inspectorOpen={inspectorOpen}
          contextMenu={contextMenu}
          articleView={
            (url || entryId) && !isPdf && !blocked && viewReady
              ? {
                  value: htmlReaderView,
                  onChange: switchView,
                }
              : undefined
          }
        />
        <div
          className={cx(
            css.ReaderAndInspector,
            ((hasInspector && !inspectorHidden) || searchBeside) && css.Beside
          )}
        >
          {savedResult?.available === false ? (
            <div role="status" className={css.Placeholder}>
              This saved article is unavailable.
            </div>
          ) : isResolving || (savedArticleOnly && !savedResult) ? (
            <LoadingStatus key={`${openingTarget} ${openingRevision}`} />
          ) : blocked ? (
            <div className={css.Placeholder}>
              <Typography variant="body2" color="text.disabled">
                This download can’t be displayed in the reading pane because its
                format isn’t supported.
              </Typography>
            </div>
          ) : isPdf ? (
            pdfBlobUrl ? (
              <PdfReader src={pdfBlobUrl} />
            ) : null
          ) : entryId ? (
            <ArticleReader
              key={readerRevision}
              htmlReaderView={htmlReaderView}
              savedArticle={savedArticleOnly ? savedArticle : undefined}
              loadingStopped={openingStopped}
              unsavedArticle={unsavedArticle}
              ref={articleReaderRef}
              onArticleOpened={onArticleOpened}
              onOpenInspector={indexing ? openAnnotationInspector : undefined}
              onContextMenu={contextMenu.open}
              onSwipe={swipeArticle}
              inspectedAnnotationId={
                inspectorOpen ? drawerTarget?.annotationId : undefined
              }
            />
          ) : (
            <div className={css.Placeholder}>
              <Typography
                data-testid="reader-empty"
                role={isResolving || openingStopped ? "status" : undefined}
                variant="body2"
                color="text.disabled"
              >
                {openingStopped
                  ? "Loading stopped."
                  : url && htmlReaderView === "summary"
                    ? "No saved summary. Choose Reader to load this page."
                    : url
                      ? "This page couldn’t be loaded."
                      : "Select an article"}
              </Typography>
            </div>
          )}
          {hasInspector && (
            <aside
              ref={inspectorPanel}
              onContextMenu={preventSystemMenu}
              inert={inspectorHidden}
              aria-hidden={inspectorHidden}
              className={cx(
                css.InspectorPanel,
                inspectorHidden && css.InspectorPanelHidden
              )}
              aria-label="Article details"
            >
              <div className={css.InspectorPanelContent}>
                <Inspector
                  target={{ entryId }}
                  view={inspectorView}
                  onShowTags={handleShowTags}
                  onViewChange={setInspectorView}
                  onSelectTopic={(id) =>
                    selectCollection({ id }, { keepReader: true })
                  }
                />
              </div>
            </aside>
          )}
        </div>
        {indexing && (
          <Drawer
            data-inspector-drawer
            disableRestoreFocus
            anchor="right"
            open={useInspectorDrawer && inspectorOpen && !!entryId && !blocked}
            onClose={closeInspector}
            transitionDuration={animate ? undefined : 0}
            slotProps={{
              paper: {
                role: "dialog",
                "aria-modal": true,
                "aria-label": `${drawerTarget?.annotationId ? "Annotation" : "Article"} details`,
                className: css.InspectorDrawer,
                onContextMenu: preventSystemMenu,
                ...swipeDrawer,
              },
              backdrop: { transitionDuration: animate ? undefined : 0 },
            }}
          >
            <div className={css.InspectorHeader}>
              <Typography component="h2" variant="subtitle2">
                {drawerTarget?.annotationId ? "Annotation" : "Article"} details
              </Typography>

              <IconButton
                title="Close details"
                data-testid="close-details"
                aria-label="Close details"
                onClick={closeInspector}
              >
                <CloseIcon />
              </IconButton>
            </div>
            {entryId && drawerTarget && useInspectorDrawer && inspectorOpen && (
              <Inspector
                target={drawerTarget}
                showHeading={false}
                onShowTags={handleShowTags}
                onSelectTopic={(id) => {
                  selectCollection({ id }, { keepReader: true });
                  closeInspector();
                }}
                view={
                  drawerTarget.annotationId
                    ? annotationInspectorView
                    : inspectorView
                }
                onViewChange={
                  drawerTarget.annotationId
                    ? setAnnotationInspectorView
                    : setInspectorView
                }
              />
            )}
          </Drawer>
        )}
      </div>
    </div>
  );
}
