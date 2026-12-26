import {
  isCollectionFilter,
  type CollectionFilter,
} from "../../collectionFilter";
import type { LibraryFilter } from "../../libraryFilter";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import useRouter from "../../hooks/useRouter";
import { usePlatform } from "../../platform/Platform";
import { useNavigationState } from "../../providers/NavigationContext";
import { historyPeriodFromId } from "../../readingHistory";
import { ALL_ENTITIES, IMPORTED, TRASH } from "../../Shortcuts";
import type { NavigationState } from "../../types";
import { readStartupView, type StartupCollection } from "./startupViewSnapshot";

export type StartupView = NonNullable<
  Awaited<ReturnType<typeof readStartupView>>
>;

function collectionState(collection: StartupCollection): NavigationState {
  switch (collection.kind) {
    case "all":
      return { shortcutId: ALL_ENTITIES.id };
    case "imported":
      return { shortcutId: IMPORTED.id };
    case "trash":
      return { shortcutId: TRASH.id };
    case "article":
      return { articleScopeId: collection.id };
    case "feed":
      return { feedId: collection.id };
    case "topic":
      return { topicId: collection.id };
    case "site":
      return { siteHostname: collection.id };
    case "smartFolder":
      return { smartFolderId: collection.id };
    case "history":
      return { historyPeriod: historyPeriodFromId(collection.id) };
    case "tags":
      return { tagIds: collection.ids };
  }
}

function scopeKey(state: NavigationState) {
  return JSON.stringify([
    state.shortcutId,
    state.articleScopeId,
    state.feedId,
    state.topicId,
    state.siteHostname,
    state.smartFolderId,
    state.historyPeriod,
    state.tagIds,
  ]);
}

export function useRestoreStartupView(
  setFilter: (filter: CollectionFilter) => void,
  setLibraryFilter: (filter: LibraryFilter) => void
) {
  const index = useIndexStatus()?.state;
  const platform = usePlatform();
  const { state, search } = useRouter();
  const { selectCollectionState } = useNavigationState();
  const initiallyInitializing = useRef(index === "preparing");
  const [restored, setRestored] = useState<{
    snapshot: StartupView;
    scope: string;
  }>();
  const current = useRef({ state, search, selectCollectionState });
  useLayoutEffect(() => {
    current.current = { state, search, selectCollectionState };
  }, [state, search, selectCollectionState]);

  useEffect(() => {
    if (index !== "preparing") {
      initiallyInitializing.current = false;
      return;
    }
    if (!initiallyInitializing.current) return;
    const initial = current.current;
    if (initial.state.entryId || initial.state.url || initial.search) return;
    let cancelled = false;

    void (async () => {
      try {
        const snapshot = await readStartupView(await platform.getLibrary());
        if (
          !snapshot ||
          cancelled ||
          current.current.state !== initial.state ||
          current.current.search
        )
          return;
        const collection = collectionState(snapshot.collection);
        current.current.selectCollectionState(collection);
        if (isCollectionFilter(snapshot.filter)) setFilter(snapshot.filter);
        if (snapshot.libraryFilter) setLibraryFilter(snapshot.libraryFilter);
        setRestored({ snapshot, scope: scopeKey(collection) });
      } catch {
        // This session can browse when the live list becomes available.
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [platform, setFilter, setLibraryFilter, index]);

  if (restored && (index === "off" || restored.scope !== scopeKey(state))) {
    setRestored(undefined);
    return undefined;
  }
  return restored?.snapshot;
}
