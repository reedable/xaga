import { useEffect, useState, type ReactNode } from "react";
import { usePlatform, type IndexStatus } from "../platform/Platform";
import { IndexStatusContext } from "./IndexStatusContext";

export function IndexStatusProvider({ children }: { children: ReactNode }) {
  const platform = usePlatform();
  const [status, setStatus] = useState<IndexStatus>();

  useEffect(() => {
    let cancelled = false;
    let announced = false;
    const unlisten = platform
      .onIndexStatusChanged((next) => {
        announced = true;
        if (!cancelled) setStatus(next);
      })
      .catch(() => undefined);
    // Listen first, so that no change falls between the read and the events.
    void unlisten
      .then(() => platform.getIndexStatus())
      .catch((): IndexStatus => ({ state: "failed" }))
      .then((current) => {
        if (!cancelled && !announced) setStatus(current);
      });
    return () => {
      cancelled = true;
      void unlisten.then((dispose) => dispose?.());
    };
  }, [platform]);

  return (
    <IndexStatusContext.Provider value={status}>
      {children}
    </IndexStatusContext.Provider>
  );
}
