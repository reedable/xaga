import { useCallback, useContext, type RefObject } from "react";
import { usePlatform } from "../platform/Platform";
import type { CreateTopicInput } from "../platform/Platform";
import TopicsContext from "../providers/TopicsContext";
import type { Filter, Topic, TopicSort } from "../types";
import sortByUnreadCount from "../utils/sortByUnreadCount";
import { useSidebar } from "./useSidebar";

export function useTopics(abortControllerRef: RefObject<AbortController>) {
  const ctx = useContext(TopicsContext);
  if (!ctx) throw new Error("useTopics must be used inside TopicsProvider");

  const {
    topics,
    hasLoaded = false,
    pinnedTopicIds,
    setTopics,
    setTopicPinned,
  } = ctx;

  const platform = usePlatform();
  const { listTopics } = useSidebar(abortControllerRef);

  const createTopic = useCallback(
    async (topic: CreateTopicInput) => {
      const signal = abortControllerRef.current.signal;
      const created = await platform.createTopic(signal, topic);
      setTopics((prev) => [...prev, created].sort(sortByUnreadCount));
      return created;
    },
    [abortControllerRef, platform, setTopics]
  );

  const saveTopic = useCallback(
    async (topic: Topic) => {
      const signal = abortControllerRef.current.signal;
      return await platform.saveTopic(signal, topic);
    },
    [abortControllerRef, platform]
  );

  const reloadTopic = useCallback(
    async (id: string) => {
      const signal = abortControllerRef.current.signal;
      const topic = await platform.readTopic(signal, id);
      signal.throwIfAborted();
      setTopics((previous) =>
        previous.map((value) =>
          value.id === id
            ? {
                ...topic,
                entryCount: value.entryCount,
                unreadCount: value.unreadCount,
                savedCount: value.savedCount,
              }
            : value
        )
      );
    },
    [abortControllerRef, platform, setTopics]
  );

  const deleteTopic = useCallback(
    async (id: string, smartFolderIds: string[]) => {
      const signal = abortControllerRef.current.signal;
      await platform.deleteTopic(signal, id, smartFolderIds);
    },
    [abortControllerRef, platform]
  );

  const listTopicEntities = useCallback(
    async (id: string, filter: Filter, sort: TopicSort) => {
      const signal = abortControllerRef.current.signal;
      try {
        return await platform.listTopicEntities(signal, id, filter, sort);
      } catch {
        return undefined;
      }
    },
    [abortControllerRef, platform]
  );

  const requestTopics = useCallback(async () => {
    const results = await listTopics(sortByUnreadCount);
    if (results) setTopics(results);
  }, [listTopics, setTopics]);

  return {
    topics,
    hasLoaded,
    pinnedTopicIds,
    setTopicPinned,
    requestTopics,
    createTopic,
    saveTopic,
    reloadTopic,
    deleteTopic,
    listTopicEntities,
  };
}
