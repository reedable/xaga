import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
} from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useReadingPane } from "../providers/ReadingPaneContext";
import { useNavigationState } from "../providers/NavigationContext";
import {
  isAnnotation,
  isCollection,
  isEntry,
  isPartialAnnotation,
  type Annotation,
  type Collection,
  type Entry,
  type HtmlReaderView,
  type ManagedEntity,
  type NavigationState,
} from "../types";
import Logger from "../utils/Logger";
import { ALL_ENTITIES, favoriteArticleId } from "../collections";
import type { ResolvedFavorite } from "../utils/projectFavoriteTree";
import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import { historyPeriodOf } from "../readingHistory";
import validateSearchInput from "../utils/validateSearchInput";

const logger = Logger.getLogger("useRouter");

let maxHistoryIdx = 0;
let openingRevision = 0;

// True when two routes would show the same content, so navigating from one to
// the other is a no-op that should not grow the history. mimeType is excluded:
// it is derived by the content loader and restored via replaceMimeType, so two
// routes differing only in mimeType point at the same content.
function isSameNavigation(a: NavigationState, b: NavigationState) {
  return (
    JSON.stringify(a.tagIds) === JSON.stringify(b.tagIds) &&
    a.collectionId === b.collectionId &&
    !!a.isFavorite === !!b.isFavorite &&
    a.openingFeedId === b.openingFeedId &&
    a.entryId === b.entryId &&
    a.annotationId === b.annotationId &&
    a.url === b.url
  );
}

// Another article is not the favorite whose own items are listed, so All Items opens.
function leaveFavoriteArticle(
  state: NavigationState,
  entryId?: string
): NavigationState {
  const listed = favoriteArticleId(state);
  return listed && listed !== entryId
    ? { ...state, collectionId: ALL_ENTITIES.id, isFavorite: undefined }
    : state;
}

export default function useRouter() {
  const navigate = useNavigate();
  const savedHistory = useHistoryNavigation();
  const readingPane = useReadingPane();
  const activateContent = readingPane?.activate;
  const { state, selectCollectionState, replaceArticleView } =
    useNavigationState();
  const [searchParams] = useSearchParams();
  const rawSearch = searchParams.get("search");
  const search = useMemo(() => validateSearchInput(rawSearch), [rawSearch]);

  const stateRef = useRef(state);
  useLayoutEffect(() => {
    stateRef.current = state;
  }, [state]);

  const currentIdx =
    (window.history.state as { idx?: number } | null)?.idx ?? 0;

  const canGoBack = savedHistory?.enabled
    ? savedHistory.canGoBack
    : currentIdx > 0;
  const canGoForward = savedHistory?.enabled
    ? savedHistory.canGoForward
    : currentIdx < maxHistoryIdx;

  const selectCollection = useCallback(
    (
      collection: Pick<Collection, "id">,
      {
        isFavorite,
        keepReader = false,
      }: { isFavorite?: boolean; keepReader?: boolean } = {}
    ) => {
      const next: NavigationState = {
        ...(keepReader && {
          entryId: state.entryId,
          entryResourceReference: state.entryResourceReference,
          annotationId: state.annotationId,
          url: state.url,
          mimeType: state.mimeType,
          openingFeedId: state.openingFeedId,
          openingOrigin: state.openingOrigin,
          openingRevision: state.openingRevision,
          localHistoryReplay: state.localHistoryReplay,
          savedArticleOnly: state.savedArticleOnly,
          articleView: state.articleView,
        }),
        collectionId: collection.id,
        ...(isFavorite && { isFavorite }),
      };
      if (
        isSameNavigation(state, next) &&
        state.tagSelectionRevision === undefined
      )
        return;
      return selectCollectionState(next);
    },
    [selectCollectionState, state]
  );

  // The open Collection is gone: list All Items and keep the readable item.
  const leaveCollection = useCallback(() => {
    selectCollectionState({
      ...stateRef.current,
      collectionId: ALL_ENTITIES.id,
      isFavorite: undefined,
      tagIds: undefined,
    });
  }, [selectCollectionState]);

  // One Tag is a Collection. Several are browsed together.
  const selectTags = useCallback(
    (ids: string[]) => {
      const tagIds = [...new Set(ids)].sort();
      if (tagIds.length === 1) return selectCollection({ id: tagIds[0] });
      const next: NavigationState = { tagIds };
      if (
        isSameNavigation(state, next) &&
        state.tagSelectionRevision === undefined
      )
        return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, selectCollection, state]
  );

  // Committed tag identity changes preserve the current list and reader.
  const replaceTagSelection = useCallback(
    (ids: string[]) => {
      const current =
        state.tagIds ?? (state.collectionId ? [state.collectionId] : []);
      const tagIds = [...new Set(ids)].sort();
      if (JSON.stringify([...current].sort()) === JSON.stringify(tagIds))
        return;
      // The open Tag was deleted.
      if (!state.tagIds && !tagIds.length) return leaveCollection();
      const next: NavigationState = {
        ...state,
        ...(tagIds.length === 1
          ? { collectionId: tagIds[0], tagIds: undefined }
          : { tagIds }),
        tagSelectionRevision: (state.tagSelectionRevision ?? 0) + 1,
      };
      if (!state.tagIds) return selectCollectionState(next);
      return navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: next,
      });
    },
    [leaveCollection, navigate, searchParams, selectCollectionState, state]
  );

  const selectFavorite = useCallback(
    (target: ResolvedFavorite) => {
      if (!isEntry(target))
        return selectCollection(target, { isFavorite: true });
      activateContent?.();
      const next: NavigationState = {
        isFavorite: true,
        openingOrigin: "ordinary",
        openingRevision: ++openingRevision,
        entryId: target.id,
        entryResourceReference: target.reference,
        savedArticleOnly: undefined,
        url: target.url,
      };
      if (isSameNavigation(state, next)) return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, selectCollection, state, activateContent]
  );

  const selectEntry = useCallback(
    (
      entry: Entry,
      openingFeedId?: string,
      fromHistory = false,
      articleView?: HtmlReaderView
    ) => {
      activateContent?.();
      const next: NavigationState = {
        ...leaveFavoriteArticle(state, entry.id),
        openingFeedId,
        openingOrigin: fromHistory ? "history" : "ordinary",
        openingRevision: ++openingRevision,
        localHistoryReplay: undefined,
        entryId: entry.id,
        entryResourceReference: entry.reference,
        url: entry.url,
        annotationId: undefined,
        articleView,
        mimeType: undefined, // article_loader to determine mimeType
      };
      if (isSameNavigation(state, next)) return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, state, activateContent]
  );

  const selectSavedArticle = useCallback(
    (
      entryId: string,
      annotationId?: string,
      openingFeedId?: string,
      articleView?: HtmlReaderView
    ) => {
      activateContent?.();
      return navigate(`/?${searchParams.toString()}`, {
        state: {
          ...leaveFavoriteArticle(state, entryId),
          entryId,
          entryResourceReference: undefined,
          annotationId,
          openingFeedId,
          savedArticleOnly: true,
          articleView,
          url: undefined,
          mimeType: undefined,
          openingOrigin: historyPeriodOf(state.collectionId)
            ? "history"
            : "ordinary",
          openingRevision: ++openingRevision,
          localHistoryReplay: undefined,
        } satisfies NavigationState,
      });
    },
    [activateContent, navigate, searchParams, state]
  );

  const selectAnnotation = useCallback(
    (annotation: Pick<Annotation, "id" | "reference"> & { url?: string }) => {
      activateContent?.();
      const sameArticle = state.entryId === annotation.reference;
      const next: NavigationState = {
        ...leaveFavoriteArticle(state, annotation.reference),
        openingFeedId: sameArticle ? state.openingFeedId : undefined,
        openingOrigin: sameArticle ? state.openingOrigin : "ordinary",
        openingRevision: sameArticle
          ? state.openingRevision
          : ++openingRevision,
        localHistoryReplay: sameArticle ? state.localHistoryReplay : undefined,
        annotationId: annotation.id,
        entryId: annotation.reference,
        entryResourceReference: sameArticle
          ? state.entryResourceReference
          : undefined,
        savedArticleOnly: sameArticle ? state.savedArticleOnly : undefined,
        articleView: sameArticle ? state.articleView : undefined,
        // Keep the resolved presentation when only the passage changes.
        // Clearing it makes the reader backfill the URL and render again.
        url: (sameArticle ? state.url : undefined) || annotation.url,
        mimeType: sameArticle ? state.mimeType : undefined,
      };
      if (isSameNavigation(state, next)) return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, state, activateContent]
  );

  const replaceAnnotationSelection = useCallback(
    (oldId: string, replacement?: Pick<Annotation, "id" | "reference">) => {
      const current = stateRef.current;
      if (current.annotationId !== oldId) return;
      if (replacement && replacement.reference !== current.entryId) return;
      const next = { ...current, annotationId: replacement?.id };
      stateRef.current = next;
      return navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: next,
      });
    },
    [navigate, searchParams]
  );

  const clearDeletedArticle = useCallback(
    (ids: string[]) => {
      const current = stateRef.current;
      if (!current.entryId || !ids.includes(current.entryId)) return;
      const next = {
        ...leaveFavoriteArticle(current),
        entryId: undefined,
        entryResourceReference: undefined,
        annotationId: undefined,
        url: undefined,
        mimeType: undefined,
        articleView: undefined,
      };
      stateRef.current = next;
      return navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: next,
      });
    },
    [navigate, searchParams]
  );

  const selectUrl = useCallback(
    (url: string) => {
      activateContent?.();
      const next: NavigationState = {
        ...leaveFavoriteArticle(state),
        url,
        openingOrigin: "ordinary",
        openingRevision: ++openingRevision,
        localHistoryReplay: undefined,
        entryId: undefined,
        entryResourceReference: undefined,
        savedArticleOnly: undefined,
        openingFeedId: undefined,
        annotationId: undefined,
        articleView: undefined,
        mimeType: undefined, // article_loader to determine mimeType
      };
      if (isSameNavigation(state, next)) return;
      navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, state, activateContent]
  );

  // The replace functions below run after asynchronous work, so they take the
  // article view from the latest route in case the user has switched it since.

  // History-replaces the current route so it points at a saved Entry, without
  // pushing a new history entry. Used after a link followed within the reader
  // is loaded by URL and persisted: the URL is already current, but the route
  // lacks the entryId that annotations and related entities depend on.
  const replaceEntry = useCallback(
    (entry: Entry) =>
      navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: {
          ...state,
          entryId: entry.id,
          entryResourceReference: entry.reference,
          mimeType: undefined,
          articleView: stateRef.current.articleView,
        },
      }),
    [navigate, searchParams, state]
  );

  // History-replaces the current route so it carries the given url, without
  // pushing a new history entry. Used after an annotation is selected: the
  // route has the entryId (annotation.reference) but no url, which the reader
  // needs to load the entry's content.
  const replaceUrl = useCallback(
    (url: string) =>
      navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: { ...state, url, articleView: stateRef.current.articleView },
      }),
    [navigate, searchParams, state]
  );

  const replaceMimeType = useCallback(
    (mimeType: string, entryId?: string) => {
      if (mimeType === state.mimeType && entryId === state.entryId) return;
      navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: {
          ...state,
          mimeType,
          entryId,
          entryResourceReference:
            entryId === state.entryId
              ? state.entryResourceReference
              : undefined,
          annotationId: undefined,
          articleView: stateRef.current.articleView,
        },
      });
    },
    [navigate, searchParams, state]
  );

  const selectEntity = useCallback(
    (
      entity: ManagedEntity | Collection,
      openingFeedId?: string,
      fromHistory = false,
      articleView?: HtmlReaderView
    ) => {
      if (isCollection(entity)) return selectCollection(entity);
      if (isEntry(entity))
        return selectEntry(entity, openingFeedId, fromHistory, articleView);
      if (isAnnotation(entity) || isPartialAnnotation(entity))
        return selectAnnotation(entity);
      logger.error("Unknown entity type", entity);
    },
    [selectAnnotation, selectCollection, selectEntry]
  );

  const invokeSearch = useCallback(
    (searchQuery: string) => {
      const params = new URLSearchParams(searchParams);
      params.set("search", searchQuery);
      navigate(`/?${params.toString()}`, { replace: true, state });
    },
    [navigate, searchParams, state]
  );

  const clearSearch = useCallback(() => {
    const params = new URLSearchParams(searchParams);
    params.delete("search");
    navigate(`/?${params.toString()}`, { replace: true, state });
  }, [navigate, searchParams, state]);

  const goBack = useCallback(
    () => (savedHistory?.enabled ? savedHistory.go(false) : navigate(-1)),
    [navigate, savedHistory]
  );
  const goForward = useCallback(
    () => (savedHistory?.enabled ? savedHistory.go(true) : navigate(1)),
    [navigate, savedHistory]
  );

  useEffect(() => {
    maxHistoryIdx = Math.max(maxHistoryIdx, currentIdx);
  }, [currentIdx]);

  return {
    canGoBack,
    canGoForward,
    search,
    state,

    clearSearch,
    clearDeletedArticle,
    goBack,
    goForward,
    invokeSearch,
    replaceEntry,
    replaceMimeType,
    replaceUrl,
    selectAnnotation,
    replaceAnnotationSelection,
    replaceArticleView,
    selectEntity,
    selectSavedArticle,
    selectCollection,
    selectFavorite,
    leaveCollection,
    selectTags,
    replaceTagSelection,
    selectUrl,
  };
}
