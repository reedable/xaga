import { onArticleMoved } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import {
  Collapse,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  LinearProgress,
  Typography,
} from "@mui/material";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import useAbortController from "../../hooks/useAbortController";
import { useAnnotations } from "../../hooks/useAnnotations";
import type { SwipeDirection } from "../../hooks/useSwipe";
import { useAppearance } from "../../hooks/useAppearance";
import { useArticles } from "../../hooks/useArticles";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import useRouter from "../../hooks/useRouter";
import { useTextScale } from "../../hooks/useTextScale";
import { usePlatform } from "../../platform/Platform";
import {
  buildEntryHtml,
  type HtmlReaderStyle,
  type ReaderByline,
} from "../../text/buildEntryHtml";
import { prepareEntryImages } from "../../text/prepareEntryImages";
import { imageReferences } from "../../text/imageReferences";
import { markdownToHtml } from "../../text/markdownPipeline";
import {
  type Annotation,
  type HtmlReaderView,
  isAbortError,
} from "../../types";
import ArticleLoadAttempt from "../../utils/ArticleLoadAttempt";
import cx from "../../utils/cx";
import type { RowContextMenu } from "../sidebar/useRowContextMenu";
import css from "./ArticleReader.module.css";
import { HtmlReader } from "./HtmlReader";

export interface ArticleReaderHandle {
  reload: () => Promise<void>;
}

interface ArticleReaderProps {
  htmlReaderView: import("../../types").HtmlReaderView;
  savedArticle?: import("../../types").Article;
  /** Supplies a downloaded body that could not be saved. */
  unsavedArticle?: import("../../types").Article;
  className?: string;
  onOpenInspector?: (
    annotation: Pick<Annotation, "id" | "reference">,
    opener?: HTMLElement
  ) => void;
  inspectedAnnotationId?: string;
  onContextMenu?: RowContextMenu["open"];
  onSwipe?: (direction: SwipeDirection) => void;
  /** The user stopped the download of the body. */
  loadingStopped?: boolean;
  onArticleOpened?: (entryId: string, shownView: HtmlReaderView) => void;
}

const ArticleReader = forwardRef<ArticleReaderHandle, ArticleReaderProps>(
  function ArticleReader(
    {
      className,
      htmlReaderView,
      savedArticle,
      unsavedArticle,
      onOpenInspector,
      inspectedAnnotationId,
      onContextMenu,
      onSwipe,
      loadingStopped = false,
      onArticleOpened,
    },
    ref
  ) {
    const { selectUrl, replaceUrl, state } = useRouter();
    const { entryId, annotationId } = state;
    const url = savedArticle?.url ?? state.url;

    const {
      themeMode,
      xagaColors,
      htmlReaderFontFamily,
      htmlReaderFontSize,
      htmlReaderLineHeight,
    } = useAppearance();

    const platform = usePlatform();
    const { pushError } = useErrorSink();
    const [abort, abortControllerRef] = useAbortController();
    const [summaryHtml, setSummaryHtml] = useState<string | null>(null);
    const [inTrash, setInTrash] = useState(false);
    const [contentHtml, setContentHtml] = useState<string | null>(null);
    // Without a body, `contentHtml` has only the title.
    const [hasBody, setHasBody] = useState(true);
    const contentRevision = useRef(0);
    const bylineRef = useRef<(ReaderByline & { articleId: string }) | null>(
      null
    );
    const [authors, setAuthors] = useState<string[]>([]);

    const html = useMemo(() => {
      if (htmlReaderView === "summary") {
        return summaryHtml ?? (savedArticle ? contentHtml : null) ?? "";
      }
      if (!hasBody) return (summaryHtml || contentHtml) ?? "";
      return (contentHtml || summaryHtml) ?? "";
    }, [contentHtml, hasBody, htmlReaderView, savedArticle, summaryHtml]);

    // An article from the saved list shows its body in place of a summary.
    const missingSummary =
      htmlReaderView === "summary" &&
      !savedArticle &&
      !summaryHtml &&
      !!contentHtml;

    const {
      annotations,
      setAnnotationsFromArticle,
      saveAnnotation,
      replaceAnnotation,
      deleteAnnotation,
    } = useAnnotations(abortControllerRef);

    const textScale = useTextScale();
    const htmlReaderStyle: HtmlReaderStyle = useMemo(
      () => ({
        themeMode,
        palette: { xaga: xagaColors },
        fontFamily: htmlReaderFontFamily,
        fontSize: htmlReaderFontSize * textScale,
        lineHeight: htmlReaderLineHeight,
      }),
      [
        themeMode,
        xagaColors,
        htmlReaderFontFamily,
        htmlReaderFontSize,
        htmlReaderLineHeight,
        textScale,
      ]
    );

    // Resolve an entry's stored `../images/…` references to data: URIs at render.
    const resolveEntryImages = useCallback(
      (id: string, refs: string[]) =>
        platform.readEntryImages(abortControllerRef.current.signal, id, refs),
      [platform, abortControllerRef]
    );

    const {
      setFindEnabled,
      onUnreadChanged,
      onBookmarkChanged,
      onLoaderClosed,
    } = useEvents();

    const {
      loading,
      readEntry,
      loadArticle,
      findArticleByUrl,
      saveExtractedArticle,
    } = useArticles(abortControllerRef);

    useEffect(
      () =>
        onArticleMoved((article) => {
          if (article.id !== entryId) return;
          ++contentRevision.current;
          setInTrash(!!article.isTrashed);
        }),
      [entryId]
    );

    const [pendingUpdate, setPendingUpdate] = useState<{
      title: string;
      markdown: string;
      favicon: string | null;
      imageData?: Record<string, string>;
    } | null>(null);

    // Reads and renders the already-resolved article for the current route.
    // useContentLoader has classified the URL and persisted any new article
    // before navigating here, so this only reads + renders (and reloads the
    // body from the network only when an explicit reload was requested).
    const requestContent = useCallback(
      async (reload = false, conflictedId?: string) => {
        if (!url && !savedArticle) return;
        const signal = abortControllerRef.current.signal;
        const revision = ++contentRevision.current;
        if (!reload && !conflictedId) {
          setSummaryHtml(null);
          setContentHtml(null);
        }

        const attempt =
          savedArticle ||
          state.localHistoryReplay ||
          state.openingOrigin === "history"
            ? ArticleLoadAttempt.localHistory(platform, signal)
            : await ArticleLoadAttempt.create(
                platform,
                reload ? "refresh" : "render",
                signal,
                url ?? ""
              );
        let outcome: "succeeded" | "failed" | "cancelled" = "succeeded";
        try {
          const localId =
            conflictedId ?? (reload ? savedArticle?.id : undefined);
          const article = localId
            ? await platform.readArticleScope(signal, localId)
            : (savedArticle ??
              (url ? await findArticleByUrl(url, attempt) : undefined));
          if (!article) return;
          signal.throwIfAborted();
          const isUnsaved =
            !article.content && unsavedArticle?.id === article.id;
          if (isUnsaved) article.content = unsavedArticle.content;

          const title = article.title ?? "Untitled";
          const previous = bylineRef.current;
          const byline = {
            articleId: article.id,
            authors: previous?.articleId === article.id ? previous.authors : [],
            publishedAt: article.publishedAt,
          };
          bylineRef.current = byline;
          setAuthors(byline.authors);
          // The lookup reads every saved Feed, so the article never waits for it.
          // Names that miss the render are added to the open document.
          void platform.readArticleAuthors(signal, article.id).then(
            (names) => {
              if (signal.aborted || bylineRef.current !== byline) return;
              byline.authors = names;
              setAuthors(names);
            },
            (error) => {
              if (!signal.aborted && !isAbortError(error)) pushError(error);
            }
          );

          if (reload && !article.isTrashed && !savedArticle) {
            const content = (await loadArticle(article, false, attempt))
              ?.content;
            if (content) article.content = content;
          }
          const render = (value: string, showReadingTime = false) =>
            attempt.runStep("render", async () =>
              buildEntryHtml(
                await prepareEntryImages(
                  await markdownToHtml(value),
                  article.id,
                  (id, refs) => platform.readEntryImages(signal, id, refs)
                ),
                title,
                htmlReaderStyle,
                [],
                showReadingTime,
                byline
              )
            );
          // First display available local content, without waiting for remote recovery.
          const summaryHtml = article.summary
            ? await render(article.summary)
            : null;
          const contentHtml = await render(article.content, true);
          signal.throwIfAborted();
          if (revision !== contentRevision.current) return;
          setInTrash(!!article.isTrashed);
          setAnnotationsFromArticle(article);
          setSummaryHtml(summaryHtml);
          setContentHtml(contentHtml);
          setHasBody(!!article.content);
          if (conflictedId) return;
          onArticleOpened?.(article.id, htmlReaderView);
          if (
            isUnsaved ||
            savedArticle ||
            article.isTrashed ||
            state.localHistoryReplay
          )
            return;
          const enabled = await platform.getLoadRemoteImage();
          signal.throwIfAborted();
          if (enabled) {
            const summary = htmlReaderView === "summary" || !article.content;
            const source = summary ? (article.summary ?? "") : article.content;
            const patches = imageReferences(source, article.url);
            if (!patches.length) return;
            const updated = await attempt.runStep("images", () =>
              platform.recoverEntryImages(
                signal,
                article.id,
                { summary, expected: source, patches },
                attempt.id
              )
            );
            signal.throwIfAborted();
            const html = summary
              ? updated.summary
                ? await render(updated.summary)
                : null
              : await render(updated.content, true);
            signal.throwIfAborted();
            if (revision !== contentRevision.current) return;
            if (summary) setSummaryHtml(html);
            else setContentHtml(html);
          }
        } catch (error) {
          outcome = isAbortError(error) ? "cancelled" : "failed";
          if (
            !signal.aborted &&
            (!conflictedId || revision === contentRevision.current)
          ) {
            pushError(
              conflictedId
                ? {
                    code: "app:error",
                    message: "Couldn’t reload the article from its saved file.",
                    detail: String(error),
                  }
                : error
            );
          }
        } finally {
          await attempt.complete(outcome);
        }
      },
      [
        platform,
        pushError,
        abortControllerRef,
        findArticleByUrl,
        htmlReaderStyle,
        htmlReaderView,
        loadArticle,
        onArticleOpened,
        savedArticle,
        unsavedArticle,
        state.localHistoryReplay,
        state.openingOrigin,
        setAnnotationsFromArticle,
        url,
      ]
    );

    const handleConfirmUpdate = useCallback(async () => {
      if (!entryId) return;
      if (!pendingUpdate) return;

      const entry = await readEntry(entryId);
      if (!entry) return;

      const article = await saveExtractedArticle(entry, pendingUpdate);
      if (!article) return;

      setPendingUpdate(null);
      setAnnotationsFromArticle(article);

      const title = article.title ?? "Untitled";
      const render = async (markdown: string, showReadingTime = false) =>
        buildEntryHtml(
          await prepareEntryImages(
            await markdownToHtml(markdown),
            article.id,
            resolveEntryImages
          ),
          title,
          htmlReaderStyle,
          [],
          showReadingTime,
          {
            authors: bylineRef.current?.authors ?? [],
            publishedAt: article.publishedAt,
          }
        );
      setSummaryHtml(article.summary ? await render(article.summary) : null);
      setContentHtml(await render(article.content, true));
      setHasBody(!!article.content);
    }, [
      entryId,
      htmlReaderStyle,
      pendingUpdate,
      readEntry,
      resolveEntryImages,
      saveExtractedArticle,
      setAnnotationsFromArticle,
    ]);

    useImperativeHandle(
      ref,
      () => ({
        reload: () => requestContent(true),
      }),
      [requestContent]
    );

    useEffect(() => {
      abort();
      requestContent();
      return abort;
    }, [abort, requestContent]);

    useEffect(
      () =>
        onDocumentConflict(({ kind, id }) => {
          if (kind === "entry" && id === entryId) {
            setPendingUpdate(null);
            void requestContent(false, id);
          }
        }),
      [entryId, requestContent]
    );

    // ID-only annotation navigation needs a URL lookup. List rows already carry
    // the parent's URL, and same-article selections retain the resolved URL;
    // neither should need this backfill or an extra reader load.
    useEffect(() => {
      if (!annotationId) return;
      if (!entryId) return;
      if (url) return;

      (async () => {
        const entry = await readEntry(entryId);
        if (entry) replaceUrl(entry.url);
      })();
    }, [annotationId, entryId, url, readEntry, replaceUrl]);

    useEffect(() => {
      setFindEnabled(!missingSummary && !!(summaryHtml || contentHtml));

      return () => {
        setFindEnabled(false);
      };
    }, [missingSummary, summaryHtml, contentHtml, setFindEnabled]);

    useEffect(() => {
      return onUnreadChanged((entries) => {
        console.log("onUnreadChanged", entries);
      });
    }, [onUnreadChanged]);

    useEffect(() => {
      return onBookmarkChanged((entry) => {
        // TODO Implement me
        console.log("onBookmarkChanged", entry);
      });
    }, [onBookmarkChanged]);

    useEffect(() => {
      let active = true;
      let pendingCapture: string | null = null;
      setPendingUpdate(null);
      const unsubscribe = onLoaderClosed((capture) => {
        if (!active || capture.loaderUrl !== url || !capture.samePage) return;
        if (capture.processing) {
          pendingCapture = capture.captureId;
          return;
        }
        if (!capture.captureId || pendingCapture !== capture.captureId) return;
        pendingCapture = null;
        if (capture.error) pushError(capture.error);
        if (capture.article?.markdown) setPendingUpdate(capture.article);
      });
      return () => {
        active = false;
        unsubscribe();
      };
    }, [entryId, inTrash, onLoaderClosed, pushError, url]);

    return (
      <>
        <div className={css.Content}>
          <div className={css.Entry}>
            <div
              className={cx(
                css.ProgressBar,
                contentHtml && css.ProgressBarLoaded
              )}
            >
              <Collapse in={Boolean(url && loading)}>
                <LinearProgress variant="indeterminate" />
              </Collapse>
            </div>

            {loadingStopped && !hasBody && !summaryHtml ? (
              <Typography
                role="status"
                variant="body2"
                color="text.disabled"
                className={css.Message}
              >
                Loading stopped.
              </Typography>
            ) : missingSummary ? (
              <Typography
                data-testid="summary-empty"
                role="status"
                variant="body2"
                color="text.disabled"
                className={css.Message}
              >
                No saved summary. Choose Reader to read this article.
              </Typography>
            ) : (
              (summaryHtml || contentHtml) && (
                <HtmlReader
                  className={cx(className)}
                  html={html}
                  authors={authors}
                  readOnly={inTrash}
                  entryId={entryId}
                  annotations={annotations}
                  annotationId={annotationId}
                  onClickLink={selectUrl}
                  onOpenInspector={onOpenInspector}
                  inspectedAnnotationId={inspectedAnnotationId}
                  onContextMenu={onContextMenu}
                  onSwipe={onSwipe}
                  onSaveAnnotation={saveAnnotation}
                  onReplaceAnnotation={replaceAnnotation}
                  onDeleteAnnotation={deleteAnnotation}
                />
              )
            )}
          </div>
        </div>

        <AlertDialog
          open={pendingUpdate !== null}
          onClose={() => setPendingUpdate(null)}
        >
          <DialogTitle>Update article?</DialogTitle>
          <DialogContent>
            <DialogContentText>
              The page differs from your saved version. Updating replaces the
              saved title, text, and images. Your tags, bookmark, highlights,
              and comments will stay. You can’t undo this action.
            </DialogContentText>
          </DialogContent>
          <DialogActions>
            <Button
              data-testid="keep-article"
              onClick={() => setPendingUpdate(null)}
            >
              Keep Old
            </Button>
            <Button data-testid="update-article" onClick={handleConfirmUpdate}>
              Update
            </Button>
          </DialogActions>
        </AlertDialog>
      </>
    );
  }
);

export default ArticleReader;
