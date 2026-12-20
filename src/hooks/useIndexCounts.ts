import { useEffect, useState } from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { usePlatform, type Platform } from "../platform/Platform";
import type { Counts } from "../utils/collectionCounts";
import { debounced } from "../utils/Decorator";
import { useCollectionFilter } from "./useCollectionFilter";
import { useErrorSink } from "./useErrorSink";
import { subscribe } from "./useEvents";

type CountsById = ReadonlyMap<string, Counts>;

/**
 * Reads counts by Collection ID while the Sidebar shows counts, and reads them again
 * when an unread or Saved state changes or the index applies a change. Under All it
 * keeps the last counts and requests nothing. Undefined until the first read.
 * A new `read` function starts a new read, so callers must keep it stable.
 */
export function useIndexCounts(
  read: (platform: Platform, signal: AbortSignal) => Promise<CountsById>,
  enabled: boolean
): CountsById | undefined {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { countKind } = useCollectionFilter();
  const [counts, setCounts] = useState<CountsById>();
  const active = enabled && countKind !== null && countKind !== "match";

  useEffect(() => {
    if (!active) return;
    const controller = new AbortController();
    let revision = 0;
    const refresh = async () => {
      if (controller.signal.aborted) return;
      const request = ++revision;
      try {
        const result = await read(platform, controller.signal);
        if (!controller.signal.aborted && request === revision)
          setCounts(result);
      } catch (error) {
        if (!controller.signal.aborted && request === revision)
          pushError(error);
      }
    };
    void refresh();
    const refreshLater = debounced(refresh, { wait: 400 });
    const stops = [
      subscribe(() => platform.onUnreadChanged(refreshLater)),
      subscribe(() => platform.onEmbeddingsChanged(refreshLater)),
      onSavedStateChanged(platform, refreshLater),
    ];
    return () => {
      controller.abort();
      stops.forEach((stop) => stop());
    };
  }, [active, platform, pushError, read]);

  return counts;
}
