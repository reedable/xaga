import { useCallback, useEffect, useRef, useState } from "react";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "./useErrorSink";

/** How long the bar stays full after a load ends. */
const FULL_MS = 100;

/** One page load, from its start until the bar for it disappears. */
export interface ArticleLoad {
  id: number;
  url: string;
  /** `performance.now()` when the load started. */
  startedAt: number;
  /** The Article load timeout when the load started; undefined until it is read. */
  timeoutMs?: number;
  ended: boolean;
}

export type TrackLoad = <T>(
  url: string,
  signal: AbortSignal,
  load: () => Promise<T>
) => Promise<T>;

/**
 * Tracks page loads for the address bar's progress bar. Returns the load to show
 * for `url`: one still running, otherwise one that has just ended. A load that is
 * aborted is dropped at once.
 */
export function useArticleLoads(url: string | undefined) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [loads, setLoads] = useState<ArticleLoad[]>([]);
  const nextId = useRef(0);
  const timers = useRef(new Set<ReturnType<typeof setTimeout>>());
  useEffect(() => {
    const pending = timers.current;
    return () => pending.forEach(clearTimeout);
  }, []);

  const trackLoad: TrackLoad = useCallback(
    async (loadUrl, signal, load) => {
      if (signal.aborted) return load();
      const id = nextId.current++;
      const update = (change: Partial<ArticleLoad>) =>
        setLoads((current) =>
          current.map((item) =>
            item.id === id ? { ...item, ...change } : item
          )
        );
      const remove = () =>
        setLoads((current) => current.filter((item) => item.id !== id));

      setLoads((current) => [
        ...current,
        { id, url: loadUrl, startedAt: performance.now(), ended: false },
      ]);
      signal.addEventListener("abort", remove, { once: true });
      // The load does not wait for the setting; the bar catches up once it is read.
      platform
        .getFetchSettings()
        .then(({ loaderTimeoutSecs }) =>
          update({ timeoutMs: Number(loaderTimeoutSecs) * 1000 })
        )
        .catch(pushError);
      try {
        return await load();
      } finally {
        signal.removeEventListener("abort", remove);
        if (!signal.aborted) {
          update({ ended: true });
          const timer = setTimeout(() => {
            timers.current.delete(timer);
            remove();
          }, FULL_MS);
          timers.current.add(timer);
        }
      }
    },
    [platform, pushError]
  );

  const current = loads.filter((load) => load.url === url);
  const articleLoad = current.find((load) => !load.ended) ?? current.at(-1);
  return { articleLoad, trackLoad };
}
