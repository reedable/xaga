import { useEffect, useState } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import type { ListRange } from "react-virtuoso";
import { usePlatform } from "../../platform/Platform";
import type { NavigationState } from "../../types";
import type { useEntityListData } from "./useEntityListData";
import {
  maxStartupRows,
  saveStartupView,
  summarizeStartupRow,
} from "./startupViewSnapshot";

export function useStartupViewSnapshot(
  data: ReturnType<typeof useEntityListData>,
  { entryId, annotationId }: NavigationState,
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
      const { collection } = snapshotResult;
      const rows = displayEntities.slice(start, end).map((entity) => ({
        ...summarizeStartupRow(entity),
        ...(collection.kind === "history" && {
          visitedAt: findVisitedAt(entity.id),
          articleView: findVisitView(entity.id),
        }),
        ...(collection.kind === "imported" && {
          importedAt: findImportedAt(entity.id),
        }),
      }));
      void saveStartupView(path, {
        collection,
        // The filter also applies to the Sidebar, so save it for every list.
        filter,
        libraryFilter,
        topicSort: collection.kind === "topic" ? topicSort : undefined,
        selection: entryId ? { articleId: entryId, annotationId } : undefined,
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
    entryId,
    annotationId,
    libraryFilter,
    libraryPending,
    findVisitedAt,
    findVisitView,
    findImportedAt,
  ]);

  return setRange;
}
