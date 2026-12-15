import { onCommentSaved } from "../events/commentSaved";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import { subscribe } from "./useEvents";
import { useErrorSink } from "./useErrorSink";
import { usePlatform } from "../platform/Platform";
import { isPartialAnnotation, type Annotation, type Article } from "../types";

export function useAnnotations(abortControllerRef: RefObject<AbortController>) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const articleId = useRef<string | null>(null);
  const [annotations, setAnnotations] = useState<Annotation[]>([]);

  /** Called after readArticle() resolves to hydrate state from disk. */
  const setAnnotationsFromArticle = useCallback((article: Article) => {
    articleId.current = article.id;
    setAnnotations(article.annotations ?? []);
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    let revision = 0;
    const refresh = async () => {
      const id = articleId.current;
      if (!id) return;
      const request = ++revision;
      try {
        const article = await platform.readArticleScope(controller.signal, id);
        if (
          !controller.signal.aborted &&
          articleId.current === id &&
          request === revision
        )
          setAnnotations(article.annotations);
      } catch (error) {
        if (!controller.signal.aborted) pushError(error);
      }
    };
    const cleanups = [
      onCommentSaved((saved, annotationId) => {
        if (annotationId === undefined || articleId.current !== saved.id)
          return;
        ++revision;
        const updated = saved.annotations.find(({ id }) => id === annotationId);
        setAnnotations((current) =>
          current.map((annotation) => {
            return annotation.id === annotationId && updated
              ? { ...annotation, content: updated.content }
              : annotation;
          })
        );
      }),
      subscribe(() =>
        platform.onAnnotationChanged((entity) => {
          if (
            isPartialAnnotation(entity) &&
            entity.reference === articleId.current
          )
            void refresh();
        })
      ),
      subscribe(() =>
        platform.onAnnotationReplaced(({ entity }) => {
          if (
            isPartialAnnotation(entity) &&
            entity.reference === articleId.current
          )
            void refresh();
        })
      ),
      subscribe(() => platform.onAnnotationRemoved(() => void refresh())),
    ];
    return () => {
      controller.abort();
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [platform, pushError]);

  /** Creates or updates an annotation. The caller owns the id. createdAt is set by the backend. */
  const saveAnnotation = useCallback(
    async (
      annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
    ): Promise<void> => {
      const signal = abortControllerRef.current.signal;
      const updatedArticle = await platform.addAnnotation(signal, annotation);
      setAnnotations(updatedArticle.annotations);
    },
    [abortControllerRef, platform]
  );

  /** Replaces an annotation under a new id — the color-change path (delete/create).
   * The caller owns both ids; `annotation.id` is the new one. */
  const replaceAnnotation = useCallback(
    async (
      oldId: string,
      annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
    ): Promise<void> => {
      const signal = abortControllerRef.current.signal;
      const updatedArticle = await platform.replaceAnnotation(
        signal,
        oldId,
        annotation,
        true
      );
      setAnnotations(updatedArticle.annotations);
    },
    [abortControllerRef, platform]
  );

  /** Removes an annotation by id. */
  const removeAnnotation = useCallback(
    async (annotation: Pick<Annotation, "id" | "reference">): Promise<void> => {
      const signal = abortControllerRef.current.signal;
      const updatedArticle = await platform.removeAnnotation(
        signal,
        annotation
      );
      setAnnotations(updatedArticle.annotations);
    },
    [abortControllerRef, platform]
  );

  return {
    annotations,
    setAnnotationsFromArticle,
    saveAnnotation,
    replaceAnnotation,
    removeAnnotation,
  };
}
