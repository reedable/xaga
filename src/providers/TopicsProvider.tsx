import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { usePins } from "./PinsContext";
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
  const { pins, setPin } = usePins();
  const topics = useMemo(
    () =>
      (rawTopics ?? []).map((value) => ({
        ...value,
        isPinned: pins.some(
          (pin) => pin.type === "topic" && pin.id === value.id
        ),
      })),
    [rawTopics, pins]
  );

  const pinnedTopicIds = useMemo(
    () => pins.flatMap((pin) => (pin.type === "topic" ? [pin.id] : [])),
    [pins]
  );
  const setTopicPinned = useCallback(
    (id: string, pinned: boolean) => {
      void setPin({ type: "topic", id }, pinned).catch(pushError);
    },
    [setPin, pushError]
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
      pinnedTopicIds,
      setTopics,
      setTopicPinned,
    }),
    [indexing, topics, rawTopics, pinnedTopicIds, setTopics, setTopicPinned]
  );

  return (
    <TopicsContext.Provider value={value}>{children}</TopicsContext.Provider>
  );
}
