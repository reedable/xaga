import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { getLayoutWidth } from "../../utils/layoutWidth";
import { Close } from "@mui/icons-material";
import { Drawer, Typography, useMediaQuery } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import {
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import useAbortController from "../../hooks/useAbortController";
import { useAppearance } from "../../hooks/useAppearance";
import { useArticleLoads } from "../../hooks/useArticleLoads";
import { useContentLoader } from "../../hooks/useContentLoader";
import { useReadingPane } from "../../providers/ReadingPaneContext";
import useRouter from "../../hooks/useRouter";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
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

type EntityViewProps = {
  className?: string;
  searchPanelRef?: RefObject<HTMLDivElement | null>;
};

const logger = Logger.getLogger("EntityView");

export function EntityView({ className, searchPanelRef }: EntityViewProps) {
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { state, selectTopic } = useRouter();
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const savedHistory = useHistoryNavigation();
  const historyEnabled = savedHistory?.enabled;
  const rememberOpened = savedHistory?.opened;
  const latestHistoryState = useRef(state);
  latestHistoryState.current = state;
  const recordedOpening = useRef<number | undefined>(undefined);
  const { openingOrigin, openingRevision, localHistoryReplay } = state;
  const onArticleOpened = useCallback(
    (id: string) => {
      if (
        openingRevision === undefined ||
        recordedOpening.current === openingRevision
      )
        return;
      if (latestHistoryState.current.openingRevision !== openingRevision)
        return;
      recordedOpening.current = openingRevision;
      if (!historyEnabled) return;
      rememberOpened?.(latestHistoryState.current, id);
      if (localHistoryReplay && openingOrigin === "ordinary")
        void platform.recordHistoryVisit(id).catch(pushError);
    },
    [
      openingOrigin,
      openingRevision,
      platform,
      pushError,
      historyEnabled,
      rememberOpened,
      localHistoryReplay,
    ]
  );
  const { htmlReaderView: globalView, htmlReaderViewReady } = useAppearance();
  const {
    entryId,
    annotationId,
    url,
    mimeType,
    openingFeedId,
    savedArticleOnly,
  } = state;
  const feeds = useContext(FeedsContext);
  const feedView = feeds?.feeds.find(
    (feed) => feed.id === openingFeedId
  )?.articleView;
  const viewReady =
    (savedArticleOnly || !openingFeedId || !feeds || feeds.hasLoaded) &&
    (feedView !== undefined || htmlReaderViewReady);
  const target = url ?? entryId;
  const [presentation, setPresentation] = useState<{
    target: string | undefined;
    openingFeedId: string | undefined;
    view?: HtmlReaderView;
  }>({ target, openingFeedId });
  const sameTarget =
    presentation.target === target &&
    presentation.openingFeedId === openingFeedId;
  if (!sameTarget) setPresentation({ target, openingFeedId });
  const htmlReaderView =
    (sameTarget ? presentation.view : undefined) ?? feedView ?? globalView;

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
  const { onAnnotationReplaced, onAnnotationRemoved } = useEvents();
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
      onAnnotationRemoved((id) => {
        setDrawerTarget((current) =>
          current?.annotationId === id ? { entryId: current.entryId } : current
        );
      }),
    [onAnnotationRemoved]
  );

  useEffect(() => {
    if (inspectorOpen || !restoreInspectorFocus.current) return;
    restoreInspectorFocus.current = false;
    // Restore the tooltip opener when it survives; otherwise use the reader.
    if (inspectorReturnFocus.current?.isConnected)
      inspectorReturnFocus.current.focus();
    else containerRef.current?.querySelector("iframe")?.focus();
  }, [inspectorOpen]);
  const showTagsInSidebar = useReadingPane()?.showTagsInSidebar;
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
  const inspectorHidden = narrow;
  const useInspectorDrawer = inspectorHidden || !!drawerTarget?.annotationId;
  useEffect(() => {
    if (!useInspectorDrawer && inspectorOpen) {
      setInspectorOpen(false);
      requestAnimationFrame(() =>
        inspectorPanel.current
          ?.querySelector<HTMLElement>('[aria-selected="true"]')
          ?.focus()
      );
    }
  }, [useInspectorDrawer, inspectorOpen]);

  const [abort, abortControllerRef] = useAbortController();
  const { articleLoad, trackLoad } = useArticleLoads(url);
  // Resolves a bare URL (link / URL bar) into a presentation and writes the
  // result back onto the route. Returns the inline-PDF blob URL, and the URL
  // (if any) whose downloaded content was rejected.
  const { pdfBlobUrl, blockedUrl, savedArticle, resolve } = useContentLoader(
    abortControllerRef,
    trackLoad,
    onArticleOpened
  );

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
    const signal = abortControllerRef.current.signal;
    void resolveRef
      .current(
        url,
        false,
        htmlReaderView === "reader" && !localHistoryReplay,
        undefined,
        selectedEntryRef.current
      )
      .then((result) => {
        if (signal.aborted) return;
        if (result === true)
          completedLookup.current = { url, revision: openingRevision };
        setResolvedUrl(url);
      });
    return abort;
  }, [
    url,
    openingRevision,
    htmlReaderView,
    localHistoryReplay,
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
  useEffect(() => {
    if (!savedArticleOnly || !entryId) return;
    abort();
    const { signal } = abortControllerRef.current;
    void resolveRef.current("", false, false, entryId).then((result) => {
      if (!signal.aborted)
        setSavedResolution({
          revision: openingRevision,
          id: entryId,
          available: result === true,
        });
    });
    return abort;
  }, [abort, abortControllerRef, entryId, openingRevision, savedArticleOnly]);
  const savedResult =
    savedArticleOnly &&
    savedResolution?.id === entryId &&
    savedResolution?.revision === openingRevision
      ? savedResolution
      : undefined;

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

  const handleReload = useCallback(async () => {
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
  }, [entryId, url, abort, resolve, abortControllerRef, openingRevision]);

  // The current URL's downloaded content was rejected.
  const blocked = !!url && blockedUrl === url;
  const isPdf = mimeType === "application/pdf" && (!!url || savedArticleOnly);
  // Wait for local lookup or ingestion before mounting a content reader.
  const isResolving = !savedArticleOnly && !!url && resolvedUrl !== url;

  return (
    <div ref={containerRef} className={cx(className, css.LayoutContainer)}>
      <div className={css.Layout}>
        <Toolbar
          reload={entryId || url ? handleReload : null}
          reloading={reloading}
          articleLoad={articleLoad}
          trackLoad={trackLoad}
          inspectorOpener={inspectorOpener}
          onOpenInspector={
            indexing && inspectorHidden && entryId && !blocked
              ? () => {
                  inspectorReturnFocus.current = inspectorOpener.current;
                  setInspectorOpen(true);
                }
              : undefined
          }
          inspectorOpen={inspectorOpen}
          articleView={
            (url || entryId) && !isPdf && !blocked && viewReady
              ? {
                  value: htmlReaderView,
                  onChange: (view) =>
                    setPresentation({ target, openingFeedId, view }),
                }
              : undefined
          }
        />
        <div className={css.ReaderAndInspector}>
          {savedResult?.available === false ? (
            <div role="status" className={css.Placeholder}>
              This saved article is unavailable.
            </div>
          ) : isResolving || (savedArticleOnly && !savedResult) ? (
            <div role="status" className={css.Placeholder}>
              Loading…
            </div>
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
              ref={articleReaderRef}
              onArticleOpened={onArticleOpened}
              onOpenInspector={indexing ? openAnnotationInspector : undefined}
              inspectedAnnotationId={
                inspectorOpen ? drawerTarget?.annotationId : undefined
              }
            />
          ) : (
            <div className={css.Placeholder}>
              <Typography
                data-testid="reader-empty"
                role={isResolving ? "status" : undefined}
                variant="body2"
                color="text.disabled"
              >
                {url && htmlReaderView === "summary"
                  ? "No saved summary. Choose Reader to load this page."
                  : "Select an article"}
              </Typography>
            </div>
          )}
          {indexing && entryId && !blocked && (
            <aside
              ref={inspectorPanel}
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
                  inline
                  target={{ entryId }}
                  view={inspectorView}
                  onShowTags={handleShowTags}
                  onViewChange={setInspectorView}
                  onSelectTopic={(id) =>
                    selectTopic({ __kind: "topic", id }, true)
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
                <Close />
              </IconButton>
            </div>
            {entryId && drawerTarget && useInspectorDrawer && inspectorOpen && (
              <Inspector
                target={drawerTarget}
                showHeading={false}
                onShowTags={handleShowTags}
                onSelectTopic={(id) => {
                  selectTopic({ __kind: "topic", id }, true);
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
