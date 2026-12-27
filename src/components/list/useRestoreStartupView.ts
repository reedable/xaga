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
import { readStartupView, startupRoute } from "./startupViewSnapshot";

export type StartupView = NonNullable<
  Awaited<ReturnType<typeof readStartupView>>
>;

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
        const { route } = snapshot;
        current.current.selectCollectionState({
          ...route,
          savedArticleOnly: route.entryId ? true : undefined,
        });
        if (isCollectionFilter(snapshot.filter)) setFilter(snapshot.filter);
        if (snapshot.libraryFilter) setLibraryFilter(snapshot.libraryFilter);
        setRestored({ snapshot, scope: JSON.stringify(startupRoute(route)) });
      } catch {
        // This session can browse when the live list becomes available.
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [platform, setFilter, setLibraryFilter, index]);

  if (
    restored &&
    (index === "off" || restored.scope !== JSON.stringify(startupRoute(state)))
  ) {
    setRestored(undefined);
    return undefined;
  }
  return restored?.snapshot;
}
