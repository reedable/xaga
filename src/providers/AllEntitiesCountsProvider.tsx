import { useIndexStatus } from "./IndexStatusContext";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import type { AllEntitiesCounts } from "../types";
import { debounced } from "../utils/Decorator";
import AllEntitiesCountsContext from "./AllEntitiesCountsContext";

export function AllEntitiesCountsProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const indexReady = useIndexStatus()?.state === "ready";
  const [counts, setCounts] = useState<AllEntitiesCounts | null>(null);

  const refresh = useCallback(async () => {
    if (!indexReady) return;
    try {
      setCounts(await platform.getAllEntitiesCounts());
    } catch {
      setCounts(null);
    }
  }, [indexReady, platform]);

  useEffect(() => {
    if (!indexReady) return;
    void platform.getAllEntitiesCounts().then(setCounts, () => setCounts(null));
    const refreshAfterChange = debounced(refresh, { wait: 400 });
    const stopUnread = subscribe(() =>
      platform.onUnreadChanged(refreshAfterChange)
    );
    const stopEmbeddings = subscribe(() =>
      platform.onEmbeddingsChanged(refreshAfterChange)
    );
    const stopSaved = onSavedStateChanged(platform, refreshAfterChange);
    return () => {
      stopSaved();
      stopUnread();
      stopEmbeddings();
    };
  }, [indexReady, platform, refresh]);

  const value = useMemo(
    () => (indexReady ? counts : null),
    [indexReady, counts]
  );
  return (
    <AllEntitiesCountsContext.Provider value={value}>
      {children}
    </AllEntitiesCountsContext.Provider>
  );
}
