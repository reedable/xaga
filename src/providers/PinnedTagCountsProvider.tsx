import { useEffect, useMemo, useState, type ReactNode } from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import { debounced } from "../utils/Decorator";
import { PinnedTagCountsContext } from "./PinnedTagCountsContext";
import { usePins } from "./PinsContext";

/**
 * Counts the Saved articles and annotations of each pinned Tag, one request per Tag,
 * and counts again when a Saved state changes or the index applies a change.
 */
export function PinnedTagCountsProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { pins } = usePins();
  const tagIds = JSON.stringify(
    pins.flatMap((pin) => (pin.type === "tag" ? [pin.id] : []))
  );
  const [saved, setSaved] = useState<ReadonlyMap<string, number>>(new Map());

  useEffect(() => {
    if (!enabled) return;
    const ids: string[] = JSON.parse(tagIds);
    const controller = new AbortController();
    let revision = 0;
    const count = async () => {
      if (controller.signal.aborted) return;
      const request = ++revision;
      try {
        const counts = await Promise.all(
          ids.map(
            async (id) =>
              [
                id,
                await platform.countTagSaved(controller.signal, [id]),
              ] as const
          )
        );
        if (!controller.signal.aborted && request === revision)
          setSaved(new Map(counts));
      } catch (error) {
        if (!controller.signal.aborted && request === revision)
          pushError(error);
      }
    };
    void count();
    const countLater = debounced(count, { wait: 400 });
    const stops = [
      subscribe(() => platform.onEmbeddingsChanged(countLater)),
      onSavedStateChanged(platform, countLater),
    ];
    return () => {
      controller.abort();
      stops.forEach((stop) => stop());
    };
  }, [enabled, platform, pushError, tagIds]);

  const value = useMemo(() => ({ saved }), [saved]);
  return (
    <PinnedTagCountsContext.Provider value={value}>
      {children}
    </PinnedTagCountsContext.Provider>
  );
}
