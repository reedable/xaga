import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { useCollectionFilter } from "../hooks/useCollectionFilter";
import { subscribe } from "../hooks/useEvents";
import { useIndexReadErrors } from "../hooks/useIndexReadErrors";
import type { LibraryMatches } from "../libraryFilter";
import { usePlatform } from "../platform/Platform";
import {
  historyPeriodFromId,
  historyPeriodId,
  standardHistoryPeriods,
  type HistoryPeriod,
} from "../readingHistory";
import { debounced } from "../utils/Decorator";
import { useHistoryNavigation } from "./HistoryNavigationContext";
import {
  LibraryMatchesContext,
  LibraryMatchesErrorContext,
} from "./LibraryMatchesContext";
import { useFavorites } from "./FavoritesContext";
import { useSmartFolders } from "./SmartFoldersContext";

/**
 * Matches the library filter once for the Sidebar's numbers and the ListView's
 * items, and matches again when the library changes.
 */
export function LibraryMatchesProvider({ children }: { children: ReactNode }) {
  const platform = usePlatform();
  const reportError = useIndexReadErrors();
  const { filter, libraryFilter, libraryFiltering } = useCollectionFilter();
  const history = useHistoryNavigation();
  const { favorites, tree } = useFavorites();
  // What each folder in Favorites holds, which decides its number.
  const favoriteGroups = useMemo(
    () => JSON.stringify(tree.filter(({ type }) => type === "group")),
    [tree]
  );
  const { folders } = useSmartFolders();
  const periodIds = useMemo(
    () =>
      JSON.stringify([
        ...new Set([
          ...standardHistoryPeriods.map(historyPeriodId),
          ...(history?.years ?? []).map(String),
          ...favorites.flatMap((favorite) =>
            favorite.type === "history" ? [favorite.id] : []
          ),
        ]),
      ]),
    [history?.years, favorites]
  );
  const revision = history?.visitRevision;
  const requestKey = JSON.stringify([filter, libraryFilter]);
  const [result, setResult] = useState<{
    key: string;
    matches: LibraryMatches;
    periodIds: string;
  }>();
  const [failedKey, setFailedKey] = useState<string>();
  const [attempt, setAttempt] = useState(0);
  // A match is costly and cannot be cancelled, so only one runs at a time.
  const running = useRef(Promise.resolve());

  useEffect(() => {
    if (!libraryFiltering) return;
    const controller = new AbortController();
    let waiting = false;
    const match = async () => {
      waiting = false;
      if (controller.signal.aborted) return;
      const periods = (JSON.parse(periodIds) as string[]).flatMap(
        (id): HistoryPeriod[] => {
          const period = historyPeriodFromId(id);
          return period ? [period] : [];
        }
      );
      try {
        const matches = await platform.matchLibrary(
          // Aborting would end the wait while the backend still works.
          new AbortController().signal,
          libraryFilter,
          filter,
          periods,
          new Date().toISOString()
        );
        if (!controller.signal.aborted) {
          setResult({ key: requestKey, matches, periodIds });
          setFailedKey(undefined);
        }
      } catch (error) {
        if (!controller.signal.aborted) {
          setFailedKey(requestKey);
          reportError(error);
        }
      }
    };
    // Changes that arrive during a match share the next one.
    const refresh = () => {
      if (waiting) return;
      waiting = true;
      running.current = running.current.then(match);
    };
    // Typing changes the filter at each keystroke, so wait for a pause.
    const first = setTimeout(refresh, 250);
    const refreshLater = debounced(async () => refresh(), { wait: 400 });
    const stops = [
      subscribe(() => platform.onUnreadChanged(refreshLater)),
      subscribe(() => platform.onEmbeddingsChanged(refreshLater)),
      onSavedStateChanged(platform, refreshLater),
    ];
    return () => {
      clearTimeout(first);
      controller.abort();
      stops.forEach((stop) => stop());
    };
    // A new History visit, or a change of a Smart Folder or of what a folder in
    // Favorites holds, also matches again.
  }, [
    libraryFiltering,
    filter,
    libraryFilter,
    requestKey,
    periodIds,
    revision,
    folders,
    favoriteGroups,
    platform,
    reportError,
    attempt,
  ]);

  // Matches of an earlier filter must not decide what this one shows.
  const matches =
    libraryFiltering && result?.key === requestKey ? result.matches : undefined;
  const failed = libraryFiltering && !matches && failedKey === requestKey;
  const error = useMemo(
    () =>
      failed
        ? {
            retry: () => {
              setFailedKey(undefined);
              setAttempt((value) => value + 1);
            },
          }
        : undefined,
    [failed]
  );

  return (
    <LibraryMatchesContext.Provider value={matches}>
      <LibraryMatchesErrorContext.Provider value={error}>
        {children}
      </LibraryMatchesErrorContext.Provider>
    </LibraryMatchesContext.Provider>
  );
}
