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
import { onSavedStateChanged } from "../events/savedChanges";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import type { Topic } from "../types";
import { debounced } from "../utils/Decorator";
import sortByTitle from "../utils/sortByTitle";
import TopicsContext, { type TopicsContextType } from "./TopicsContext";

export function TopicsProvider({ children }: { children: ReactNode }) {
  const platform = usePlatform();
  const startup = useEmbeddingStartupState();
  const indexing = startup !== "disabled";
  const { pushError } = useErrorSink();
  const [rawTopics, setRawTopics] = useState<Topic[] | undefined>();
  const setTopics = useCallback((update: SetStateAction<Topic[]>) => {
    setRawTopics((previous) =>
      typeof update === "function" ? update(previous ?? []) : update
    );
  }, []);
  const { favorites, setFavorite } = useFavorites();
  const topics = useMemo(
    () =>
      (rawTopics ?? []).map((value) => ({
        ...value,
        isFavorite: favorites.some(
          (favorite) => favorite.type === "topic" && favorite.id === value.id
        ),
      })),
    [rawTopics, favorites]
  );

  const favoriteTopicIds = useMemo(
    () =>
      favorites.flatMap((favorite) =>
        favorite.type === "topic" ? [favorite.id] : []
      ),
    [favorites]
  );
  const setTopicFavorite = useCallback(
    (id: string, favorited: boolean) => {
      void setFavorite({ type: "topic", id }, favorited).catch(pushError);
    },
    [setFavorite, pushError]
  );

  const refreshTopics = useCallback(async () => {
    const results = await platform.listTopics(new AbortController().signal);
    if (results) setTopics([...results].sort(sortByTitle));
  }, [platform, setTopics]);

  useEffect(() => {
    if (!indexing) return;
    const refresh = debounced(refreshTopics, { wait: 1000 });
    const stops = [
      subscribe(() => platform.onUnreadChanged(refresh)),
      onSavedStateChanged(platform, refresh),
    ];
    return () => stops.forEach((stop) => stop());
  }, [indexing, platform, refreshTopics]);

  useEffect(() => {
    if (!indexing) return;
    const refresh = debounced(refreshTopics, { wait: 1000 });
    return subscribe(() => platform.onEmbeddingsChanged(refresh));
  }, [indexing, platform, refreshTopics]);

  // Counts read while the index was initializing are zero.
  const wasInitializing = useRef(false);
  useEffect(() => {
    if (wasInitializing.current && startup === "available")
      void platform.listTopics(new AbortController().signal).then((results) => {
        if (results) setTopics([...results].sort(sortByTitle));
      }, pushError);
    wasInitializing.current = startup === "initializing";
  }, [startup, platform, setTopics, pushError]);

  const value = useMemo<TopicsContextType>(
    () => ({
      topics: indexing ? topics : [],
      hasLoaded: rawTopics !== undefined,
      favoriteTopicIds,
      setTopics,
      setTopicFavorite,
    }),
    [indexing, topics, rawTopics, favoriteTopicIds, setTopics, setTopicFavorite]
  );

  return (
    <TopicsContext.Provider value={value}>{children}</TopicsContext.Provider>
  );
}
