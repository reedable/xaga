import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { subscribe } from "../hooks/useEvents";
import { useIndexReadErrors } from "../hooks/useIndexReadErrors";
import { usePlatform } from "../platform/Platform";
import { emptySite } from "../sites";
import type { Site } from "../types";
import { debounced } from "../utils/Decorator";
import sortByTitle from "../utils/sortByTitle";
import { useFavorites } from "./FavoritesContext";
import SitesContext from "./SitesContext";

export function SitesProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const platform = usePlatform();
  const { favorites } = useFavorites();
  const [rawSites, setSites] = useState<Site[]>();
  const sites = useMemo(() => rawSites ?? [], [rawSites]);
  const [readFailed, setFailed] = useState(false);
  const failed = enabled && readFailed;
  const reportError = useIndexReadErrors();
  const hasLoaded = !enabled || failed || rawSites !== undefined;

  const accept = useCallback((result: Site[]) => {
    setSites([...result].sort(sortByTitle));
    setFailed(false);
  }, []);
  const reject = useCallback(
    (error: unknown) => {
      setFailed(true);
      reportError(error);
    },
    [reportError]
  );
  const refreshSites = useCallback(async () => {
    if (!enabled) return;
    try {
      accept(await platform.listSites(new AbortController().signal));
    } catch (error) {
      reject(error);
    }
  }, [enabled, platform, accept, reject]);

  useEffect(() => {
    if (!enabled) return;
    void platform.listSites(new AbortController().signal).then(accept, reject);
    const refresh = debounced(refreshSites, { wait: 400 });
    const stopEmbeddings = subscribe(() =>
      platform.onEmbeddingsChanged(refresh)
    );
    const stopUnread = subscribe(() => platform.onUnreadChanged(refresh));
    const stopSaved = onSavedStateChanged(platform, refresh);
    return () => {
      stopEmbeddings();
      stopUnread();
      stopSaved();
    };
  }, [enabled, platform, refreshSites, accept, reject]);

  const favoriteSites = useMemo(
    () =>
      favorites.flatMap((favorite) => {
        if (favorite.type !== "site" || !hasLoaded) return [];
        return [
          sites.find((site) => site.id === favorite.hostname) ??
            emptySite(favorite.hostname, rawSites === undefined),
        ];
      }),
    [favorites, sites, rawSites, hasLoaded]
  );
  const value = useMemo(
    () => ({ sites, favoriteSites, hasLoaded, failed, refreshSites }),
    [sites, favoriteSites, hasLoaded, failed, refreshSites]
  );
  return (
    <SitesContext.Provider value={value}>{children}</SitesContext.Provider>
  );
}
