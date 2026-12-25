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
  const hasLoaded = !enabled || rawSites !== undefined;

  const refreshSites = useCallback(async () => {
    if (!enabled) return;
    try {
      const result = await platform.listSites(new AbortController().signal);
      setSites([...result].sort(sortByTitle));
    } catch {
      setSites([]);
    }
  }, [enabled, platform]);

  useEffect(() => {
    if (!enabled) return;
    void platform.listSites(new AbortController().signal).then(
      (result) => setSites([...result].sort(sortByTitle)),
      () => setSites([])
    );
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
  }, [enabled, platform, refreshSites]);

  const favoriteSites = useMemo(
    () =>
      favorites.flatMap((favorite) => {
        if (favorite.type !== "site" || !hasLoaded) return [];
        return [
          sites.find((site) => site.id === favorite.hostname) ??
            emptySite(favorite.hostname),
        ];
      }),
    [favorites, sites, hasLoaded]
  );
  const value = useMemo(
    () => ({ sites, favoriteSites, hasLoaded, refreshSites }),
    [sites, favoriteSites, hasLoaded, refreshSites]
  );
  return (
    <SitesContext.Provider value={value}>{children}</SitesContext.Provider>
  );
}
