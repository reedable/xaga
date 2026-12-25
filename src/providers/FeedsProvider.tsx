import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { useFavorites } from "./FavoritesContext";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type SetStateAction,
} from "react";
import { useBookmarkImportEvents } from "../hooks/useBookmarkImportEvents";
import { importFailure } from "../utils/importFailure";
import { onSavedStateChanged } from "../events/savedChanges";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import type { ExportOutcome, Feed, ImportOutcome } from "../types";
import useAbortController from "../hooks/useAbortController";
import { debounced } from "../utils/Decorator";
import sortByTitle from "../utils/sortByTitle";
import FeedsContext, { type FeedsContextType } from "./FeedsContext";

export default function FeedsProvider({ children }: { children: ReactNode }) {
  const platform = usePlatform();
  const startup = useEmbeddingStartupState();
  const indexing = startup !== "disabled";
  useBookmarkImportEvents();
  const { pushError } = useErrorSink();
  const [error, setError] = useState<unknown>(null);
  const [loading, setLoading] = useState(false);
  const [loadingSet, setLoadingSet] = useState<Set<string>>(new Set());
  const [refreshing, setRefreshing] = useState(false);
  const refreshingRef = useRef(false);
  const [, refreshAbortRef] = useAbortController();
  const [rawFeeds, setRawFeeds] = useState<Feed[] | undefined>();
  const setFeeds = useCallback((update: SetStateAction<Feed[]>) => {
    setRawFeeds((previous) =>
      typeof update === "function" ? update(previous ?? []) : update
    );
  }, []);
  const { favorites, setFavorite } = useFavorites();
  const feeds = useMemo(
    () =>
      (rawFeeds ?? []).map((value) => ({
        ...value,
        isFavorite: favorites.some(
          (favorite) => favorite.type === "feed" && favorite.id === value.id
        ),
      })),
    [rawFeeds, favorites]
  );

  const favoriteFeedIds = useMemo(
    () =>
      favorites.flatMap((favorite) =>
        favorite.type === "feed" ? [favorite.id] : []
      ),
    [favorites]
  );
  const setFeedFavorite = useCallback(
    (id: string, favorited: boolean) => {
      void setFavorite({ type: "feed", id }, favorited).catch(pushError);
    },
    [setFavorite, pushError]
  );

  const refreshFeeds = useCallback(async () => {
    const results = await platform.listFeeds(new AbortController().signal);
    if (results) setFeeds([...results].sort(sortByTitle));
  }, [platform, setFeeds]);

  useEffect(
    () =>
      subscribe(() =>
        platform.onFeedRefreshed((updatedFeed) => {
          setFeeds((prev) =>
            prev
              .map((f) => (f.id === updatedFeed.id ? updatedFeed : f))
              .sort(sortByTitle)
          );
        })
      ),
    [platform, setFeeds]
  );

  useEffect(() => {
    if (!indexing) return;
    const refresh = debounced(refreshFeeds, { wait: 1000 });
    // Saved IDs come from the index, so a change of Saved state also waits for the
    // index to apply it.
    const stops = [
      subscribe(() => platform.onUnreadChanged(refresh)),
      subscribe(() => platform.onEmbeddingsChanged(refresh)),
      onSavedStateChanged(platform, refresh),
    ];
    return () => stops.forEach((stop) => stop());
  }, [indexing, platform, refreshFeeds]);

  // Counts read while the index was initializing are zero.
  const wasInitializing = useRef(false);
  useEffect(() => {
    if (wasInitializing.current && startup === "available")
      void platform.listFeeds(new AbortController().signal).then((results) => {
        if (results) setFeeds([...results].sort(sortByTitle));
      }, pushError);
    wasInitializing.current = startup === "initializing";
  }, [startup, platform, setFeeds, pushError]);

  // Import/export are orchestrated natively (no webview command — see
  // docs/architecture/security/command_surface.md); the outcome arrives by event. On
  // success we re-list feeds; on failure we surface the error, preserving the
  // pre-refactor UX where the JS layer drove the call.
  const handleFeedsImported = useCallback(
    async (outcome: ImportOutcome<Feed>) => {
      setError(null);
      if (outcome.error !== null) {
        setError(outcome.error);
        pushError(outcome.error);
        return;
      }
      const failure = importFailure("feeds", outcome);
      if (failure) {
        setError(failure);
        pushError(failure);
      }
      const signal = new AbortController().signal;
      try {
        const results = await platform.listFeeds(signal);
        if (results) setFeeds([...results].sort(sortByTitle));
      } catch (e) {
        setError(e);
        pushError(e);
      }
    },
    [platform, setFeeds, pushError]
  );

  const handleFeedsExported = useCallback(
    (outcome: ExportOutcome) => {
      setError(outcome.error);
      if (outcome.error !== null) pushError(outcome.error);
    },
    [pushError]
  );

  useEffect(
    () => subscribe(() => platform.onFeedsImported(handleFeedsImported)),
    [platform, handleFeedsImported]
  );

  useEffect(
    () => subscribe(() => platform.onFeedsExported(handleFeedsExported)),
    [platform, handleFeedsExported]
  );

  const value = useMemo<FeedsContextType>(
    () => ({
      error,
      loading,
      loadingFeedIds: loadingSet,
      refreshing,
      refreshingRef,
      refreshAbortRef,
      feeds,
      hasLoaded: rawFeeds !== undefined,
      favoriteFeedIds,
      setError,
      setLoading,
      setLoadingSet,
      setRefreshing,
      setFeeds,
      setFeedFavorite,
    }),
    [
      error,
      loading,
      loadingSet,
      refreshing,
      feeds,
      rawFeeds,
      favoriteFeedIds,
      refreshAbortRef,
      setFeeds,
      setFeedFavorite,
    ]
  );

  return (
    <FeedsContext.Provider value={value}>{children}</FeedsContext.Provider>
  );
}
