import { useEffect, useState } from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { usePlatform, type Platform } from "../platform/Platform";
import { debounced } from "../utils/Decorator";
import { useCollectionFilter } from "./useCollectionFilter";
import { subscribe } from "./useEvents";
import { useIndexReadErrors } from "./useIndexReadErrors";

/**
 * Reads counts while the Sidebar shows them, and reads them again when an unread or
 * Saved state changes or the index applies a change. Under a library filter, which
 * shows matches instead, it keeps the last counts and requests nothing. Undefined
 * until the first read. A new `read` function starts a new read, so callers must keep
 * it stable.
 */
export function useIndexCounts<T>(
  read: (platform: Platform, signal: AbortSignal) => Promise<T>,
  enabled: boolean
): T | undefined {
  const platform = usePlatform();
  const reportError = useIndexReadErrors();
  const { countKind, countAll } = useCollectionFilter();
  const [counts, setCounts] = useState<T>();
  const active =
    enabled && (countAll || (countKind !== null && countKind !== "match"));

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
          reportError(error);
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
  }, [active, platform, reportError, read]);

  return counts;
}
