import { useEffect, useState } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import type { ListRange } from "react-virtuoso";
import { usePlatform } from "../../platform/Platform";
import { IMPORTED } from "../../collections";
import { historyPeriodOf } from "../../readingHistory";
import { isTopic, type NavigationState } from "../../types";
import type { useEntityListData } from "./useEntityListData";
import {
  maxStartupRows,
  saveStartupView,
  startupRoute,
  summarizeStartupRow,
} from "./startupViewSnapshot";

export function useStartupViewSnapshot(
  data: ReturnType<typeof useEntityListData>,
  state: NavigationState,
  enabled: boolean
) {
  const platform = usePlatform();
  const { libraryFilter } = useCollectionFilter();
  const [library, setLibrary] = useState<{
    platform: typeof platform;
    path: string;
  }>();
  const [range, setRange] = useState<ListRange>();
  const path = library?.platform === platform ? library.path : undefined;

  useEffect(() => {
    let mounted = true;
    // This reports the open library. A switch starts a new process and WebView.
    void platform.getLibrary().then(
      (path) => {
        if (mounted) setLibrary({ platform, path });
      },
      () => {
        // A library without a known identity cannot have a snapshot.
      }
    );
    return () => {
      mounted = false;
    };
  }, [platform]);

  const {
    snapshotResult,
    selectedScope,
    displayEntities,
    filter,
    topicSort,
    loading,
    libraryPending,
    findVisitedAt,
    findVisitView,
    findImportedAt,
  } = data;
  useEffect(() => {
    if (!enabled || !path || !snapshotResult || loading || libraryPending)
      return;
    if (
      displayEntities.length &&
      (!range || range.startIndex >= displayEntities.length)
    )
      return;

    // Coalesce scroll updates while Virtuoso settles on the displayed range.
    const timer = setTimeout(() => {
      const start = range?.startIndex ?? 0;
      const end = Math.min((range?.endIndex ?? -1) + 1, start + maxStartupRows);
      const route = startupRoute(state);
      const rows = displayEntities.slice(start, end).map((entity) => ({
        ...summarizeStartupRow(entity),
        ...(historyPeriodOf(route.collectionId) && {
          visitedAt: findVisitedAt(entity.id),
          articleView: findVisitView(entity.id),
        }),
        ...(route.collectionId === IMPORTED.id && {
          importedAt: findImportedAt(entity.id),
        }),
      }));
      void saveStartupView(path, {
        route,
        // The filter also applies to the Sidebar, so save it for every list.
        filter,
        libraryFilter,
        topicSort: isTopic(selectedScope) ? topicSort : undefined,
        selection: state.entryId
          ? { articleId: state.entryId, annotationId: state.annotationId }
          : undefined,
        anchor: rows[0]?.id,
        rows,
      });
    }, 150);
    return () => clearTimeout(timer);
  }, [
    enabled,
    path,
    snapshotResult,
    displayEntities,
    range,
    filter,
    topicSort,
    loading,
    state,
    selectedScope,
    libraryFilter,
    libraryPending,
    findVisitedAt,
    findVisitView,
    findImportedAt,
  ]);

  return setRange;
}
