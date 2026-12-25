import { useEffect, useState } from "react";
import { usePlatform, type RebuildState } from "../platform/Platform";

/** How far the rebuild of the library index has come. */
export function useIndexRebuild(): RebuildState {
  const platform = usePlatform();
  const [rebuild, setRebuild] = useState<RebuildState>({ state: "idle" });

  useEffect(() => {
    let cancelled = false;
    let announced = false;
    const unlisten = platform
      .onIndexRebuildChanged((next) => {
        announced = true;
        if (!cancelled) setRebuild(next);
      })
      .catch(() => undefined);
    // Listen first, so that no change falls between the read and the events.
    void unlisten
      .then(() => platform.getIndexRebuild())
      .then((current) => {
        if (!cancelled && !announced) setRebuild(current);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      void unlisten.then((dispose) => dispose?.());
    };
  }, [platform]);

  return rebuild;
}
