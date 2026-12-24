import { useCallback, useEffect, useState, type RefObject } from "react";
import { errorCode } from "../platform/errors";
import { usePlatform } from "../platform/Platform";
import { isAbortError, type Article, type Entry } from "../types";
import ArticleLoadAttempt from "../utils/ArticleLoadAttempt";
import type { TrackLoad } from "./useArticleLoads";
import { base64ToBytes, useArticles } from "./useArticles";
import { useErrorSink } from "./useErrorSink";
import useRouter from "./useRouter";
import { useSettings } from "./useSettings";

/** Resolve a URL from local storage or ingestion, then present validated content. */
export function useContentLoader(
  abortControllerRef: RefObject<AbortController>,
  trackLoad: TrackLoad,
  onPdfOpened?: (entryId: string) => void
) {
  const platform = usePlatform();
  const { inlinePdfReader } = useSettings();
  const { pushError } = useErrorSink();
  const { replaceEntry, replaceMimeType, state } = useRouter();
  const privateHistoryOpen =
    state?.openingOrigin === "history" || state?.localHistoryReplay;
  const { findArticleByUrl, loadArticleByUrl } =
    useArticles(abortControllerRef);

  // Blob URL for an inline PDF. The hook owns the blob's lifecycle: the bytes
  // are offloaded to blob storage immediately (never retained in state) and the
  // URL is revoked on replacement and on unmount.
  const [pdfBlobUrl, setPdfBlobUrl] = useState<string | null>(null);

  // Revoking the previous URL while an iframe still displays it is safe — an
  // already-loaded document keeps its blob alive. If StrictMode is ever
  // re-enabled, the remount cleanup revokes a URL that cannot be recreated,
  // since the bytes are deliberately not retained.
  useEffect(() => {
    if (!pdfBlobUrl) return;
    return () => URL.revokeObjectURL(pdfBlobUrl);
  }, [pdfBlobUrl]);
  // The URL whose downloaded content was rejected.
  const [savedArticle, setSavedArticle] = useState<Article>();
  const [blockedUrl, setBlockedUrl] = useState<string | null>(null);

  const resolve = useCallback(
    async (
      url: string,
      refresh = false,
      allowLiveLoad = true,
      savedId?: string,
      selected?: Pick<Entry, "id" | "reference">
    ) => {
      const { signal } = abortControllerRef.current;
      if (!refresh) {
        setPdfBlobUrl(null);
        setBlockedUrl(null);
        setSavedArticle(undefined);
      }

      const attempt =
        privateHistoryOpen || savedId
          ? ArticleLoadAttempt.localHistory(platform, signal)
          : await ArticleLoadAttempt.create(
              platform,
              refresh ? "refresh" : "load",
              signal,
              url
            );
      let outcome: "succeeded" | "failed" | "cancelled" = "succeeded";
      try {
        const byId = savedId
          ? await platform.readArticle(signal, savedId)
          : undefined;
        signal.throwIfAborted();
        const resolvedUrl = byId?.url ?? url;
        if (!refresh) {
          const knownEntry = byId ?? selected;
          const stored =
            knownEntry?.reference === null
              ? null
              : await attempt.runStep("lookup", () =>
                  knownEntry
                    ? platform.readStoredPdfById(signal, knownEntry.id)
                    : platform.readStoredPdf(signal, resolvedUrl)
                );
          signal.throwIfAborted();
          if (stored) {
            if (!inlinePdfReader) {
              if (knownEntry)
                await platform.openStoredPdf(resolvedUrl, knownEntry.id);
              else await platform.openStoredPdf(resolvedUrl);
              signal.throwIfAborted();
            } else if (stored.pdfBase64) {
              setPdfBlobUrl(
                URL.createObjectURL(
                  new Blob([base64ToBytes(stored.pdfBase64)], {
                    type: "application/pdf",
                  })
                )
              );
            }
            replaceMimeType("application/pdf", savedId ?? stored.pdfEntryId);
            if (stored.pdfEntryId) onPdfOpened?.(stored.pdfEntryId);
            return true;
          }
          if (byId) {
            setSavedArticle(byId);
            return true;
          }
          const existing = await findArticleByUrl(url, attempt);
          signal.throwIfAborted();
          if (
            existing &&
            (existing.content || existing.isTrashed || !allowLiveLoad)
          ) {
            replaceEntry(existing);
            if (existing.content || existing.isTrashed) return true;
          }
          if (!allowLiveLoad) return null;
        }

        const result = await trackLoad(url, signal, () =>
          loadArticleByUrl(url, false, attempt)
        );
        signal.throwIfAborted();
        if (!result) return false;

        // Show a neutral rejection message for this URL.
        if ("blockedDownload" in result) {
          outcome = "failed";
          if (refresh) return false;
          setBlockedUrl(url);
          replaceMimeType("text/html"); // clear the loading placeholder
          return false;
        }

        if (result.mimeType === "application/pdf") {
          const bytes = "pdfBytes" in result ? result.pdfBytes : null;
          if (inlinePdfReader && bytes) {
            setPdfBlobUrl(
              await attempt.runStep("render", () =>
                URL.createObjectURL(
                  new Blob([bytes], { type: "application/pdf" })
                )
              )
            );
          } else {
            // Open only the native URL-derived, validated local PDF.
            await platform.openStoredPdf(url);
            signal.throwIfAborted();
            setPdfBlobUrl(null);
          }
          replaceMimeType("application/pdf", result.pdfEntryId);
          if (result.pdfEntryId) onPdfOpened?.(result.pdfEntryId);
          setBlockedUrl(null);
          return true;
        }

        if (result.article) {
          setPdfBlobUrl(null);
          setBlockedUrl(null);
          replaceEntry(result.article);
        }
        return true;
      } catch (error) {
        outcome = isAbortError(error) ? "cancelled" : "failed";
        if (
          !signal.aborted &&
          !(savedId && errorCode(error) === "entry:not-found")
        )
          pushError(error);
        return false;
      } finally {
        await attempt.complete(outcome);
      }
    },
    [
      abortControllerRef,
      inlinePdfReader,
      findArticleByUrl,
      loadArticleByUrl,
      platform,
      pushError,
      replaceEntry,
      replaceMimeType,
      onPdfOpened,
      privateHistoryOpen,
      trackLoad,
    ]
  );

  return { pdfBlobUrl, blockedUrl, savedArticle, resolve };
}
