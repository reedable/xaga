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
  isShortcut,
  type Annotation,
  type Collection,
  type Entry,
  type Feed,
  type HtmlReaderView,
  type ManagedEntity,
  type NavigationState,
  type Site,
  type Shortcut,
  type Topic,
} from "../types";
import Logger from "../utils/Logger";
import { ALL_ENTITIES } from "../Shortcuts";
import type {
  SmartFolderFavorite,
  TagFavorite,
} from "../utils/projectFavoriteTree";
import { useHistoryNavigation } from "../providers/HistoryNavigationContext";
import type { HistoryCollection, HistoryPeriod } from "../readingHistory";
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
    JSON.stringify(a.historyPeriod) === JSON.stringify(b.historyPeriod) &&
    a.articleScopeId === b.articleScopeId &&
    a.topicId === b.topicId &&
    a.feedId === b.feedId &&
    a.openingFeedId === b.openingFeedId &&
    a.siteHostname === b.siteHostname &&
    a.smartFolderId === b.smartFolderId &&
    a.shortcutId === b.shortcutId &&
    a.entryId === b.entryId &&
    a.annotationId === b.annotationId &&
    a.url === b.url
  );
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

  const selectTags = useCallback(
    (ids: string[]) => {
      const next: NavigationState = {
        tagIds: [...new Set(ids)].sort(),
      };
      if (
        isSameNavigation(state, next) &&
        state.tagSelectionRevision === undefined
      )
        return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, state]
  );

  // Committed tag identity changes preserve the current list and reader.
  const replaceTagSelection = useCallback(
    (ids: string[]) => {
      const tagIds = [...new Set(ids)].sort();
      if (
        !state.tagIds ||
        JSON.stringify([...state.tagIds].sort()) === JSON.stringify(tagIds)
      )
        return;
      return navigate(`/?${searchParams.toString()}`, {
        replace: true,
        state: {
          ...state,
          tagIds,
          tagSelectionRevision: (state.tagSelectionRevision ?? 0) + 1,
        },
      });
    },
    [navigate, searchParams, state]
  );

  const selectCollection = useCallback(
    (collection: Pick<Collection, "__kind" | "id">, keepReader = false) => {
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
        ...(collection.__kind === "feed"
          ? { feedId: collection.id }
          : collection.__kind === "topic"
            ? { topicId: collection.id }
            : collection.__kind === "tag"
              ? { tagIds: [collection.id] }
              : { siteHostname: collection.id }),
      };
      if (isSameNavigation(state, next)) return;
      return selectCollectionState(next);
    },
    [selectCollectionState, state]
  );

  const selectHistoryPeriod = useCallback(
    (historyPeriod: HistoryPeriod) => {
      const next = { historyPeriod };
      if (!isSameNavigation(state, next)) selectCollectionState(next);
    },
    [selectCollectionState, state]
  );

  const selectTopic = useCallback(
    (topic: Pick<Topic, "__kind" | "id">, keepReader = false) =>
      selectCollection(topic, keepReader),
    [selectCollection]
  );

  const selectFeed = useCallback(
    (feed: Feed) => selectCollection(feed),
    [selectCollection]
  );

  const selectSite = useCallback(
    (site: Site) => selectCollection(site),
    [selectCollection]
  );

  const selectShortcut = useCallback(
    (shortcut: Shortcut) => {
      const next: NavigationState = {
        shortcutId: shortcut.id,
      };
      if (isSameNavigation(state, next)) return;
      return selectCollectionState(next);
    },
    [selectCollectionState, state]
  );

  const selectSmartFolder = useCallback(
    (smartFolderId: string) => {
      const next: NavigationState = { smartFolderId };
      if (isSameNavigation(state, next)) return;
      return selectCollectionState(next);
    },
    [selectCollectionState, state]
  );

  // The open folder is gone: list All Items and keep the readable item.
  const leaveSmartFolder = useCallback(() => {
    const current = stateRef.current;
    if (!current.smartFolderId) return;
    selectCollectionState({
      ...current,
      smartFolderId: undefined,
      shortcutId: ALL_ENTITIES.id,
    });
  }, [selectCollectionState]);

  const selectArticleScope = useCallback(
    (entry: Entry) => {
      activateContent?.();
      const next: NavigationState = {
        articleScopeId: entry.id,
        openingOrigin: "ordinary",
        openingRevision: ++openingRevision,
        entryId: entry.id,
        entryResourceReference: entry.reference,
        savedArticleOnly: undefined,
        url: entry.url,
      };
      if (isSameNavigation(state, next)) return;
      return navigate(`/?${searchParams.toString()}`, { state: next });
    },
    [navigate, searchParams, state, activateContent]
  );

  const selectNavigationTarget = useCallback(
    (
      target:
        | Collection
        | Entry
        | Shortcut
        | SmartFolderFavorite
        | TagFavorite
        | HistoryCollection
    ) =>
      "__kind" in target && target.__kind === "smart-folder"
        ? selectSmartFolder(target.id)
        : "__kind" in target && target.__kind === "tag"
          ? selectTags([target.id])
          : "historyPeriod" in target
            ? selectHistoryPeriod((target as HistoryCollection).historyPeriod)
            : isEntry(target)
              ? selectArticleScope(target)
              : isShortcut(target)
                ? selectShortcut(target)
                : selectCollection(target),
    [
      selectArticleScope,
      selectShortcut,
      selectCollection,
      selectSmartFolder,
      selectTags,
      selectHistoryPeriod,
    ]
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
        ...state,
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
          ...state,
          entryId,
          entryResourceReference: undefined,
          annotationId,
          openingFeedId,
          savedArticleOnly: true,
          articleView,
          url: undefined,
          mimeType: undefined,
          openingOrigin: state.historyPeriod ? "history" : "ordinary",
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
        ...state,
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
        ...current,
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
        ...state,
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
      if (isShortcut(entity)) return selectShortcut(entity);
      if (isEntry(entity))
        return selectEntry(entity, openingFeedId, fromHistory, articleView);
      if (isAnnotation(entity) || isPartialAnnotation(entity))
        return selectAnnotation(entity);
      logger.error("Unknown entity type", entity);
    },
    [selectAnnotation, selectCollection, selectEntry, selectShortcut]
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
    selectArticleScope,
    selectEntity,
    selectSavedArticle,
    selectCollection,
    selectShortcut,
    selectNavigationTarget,
    selectSmartFolder,
    leaveSmartFolder,
    selectFeed,
    selectHistoryPeriod,
    selectSite,
    selectTopic,
    selectTags,
    replaceTagSelection,
    selectUrl,
  };
}
