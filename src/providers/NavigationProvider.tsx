import { useCallback, useMemo, useState, type ReactNode } from "react";
import { useLocation, useNavigate, type Location } from "react-router-dom";
import { ALL_ENTITIES } from "../collections";
import type { HtmlReaderView, NavigationState } from "../types";
import { NavigationContext } from "./NavigationContext";

export function NavigationProvider({ children }: { children: ReactNode }) {
  const location = useLocation();
  const navigate = useNavigate();
  const [selection, setSelection] = useState<{
    location: Location;
    state: NavigationState;
    /** Route state of the replacement that keeps this browsing selection. */
    replacement?: NavigationState;
  } | null>(null);

  // Collection browsing belongs to this visit, never to the saved history entry.
  // Every actual navigation restores its own snapshot and discards this override.
  // Replacing the article view stays on the same visit, so it keeps the override.
  const isBrowsing =
    !!selection &&
    (selection.location === location ||
      (!!selection.replacement && selection.replacement === location.state));
  if (selection && !isBrowsing) setSelection(null);

  const state = useMemo<NavigationState>(
    () =>
      selection && isBrowsing
        ? selection.state
        : ((location.state as NavigationState | null) ?? {
            collectionId: ALL_ENTITIES.id,
          }),
    [selection, isBrowsing, location]
  );
  const selectCollectionState = useCallback(
    (state: NavigationState) => {
      setSelection({ location, state });
    },
    [location]
  );
  // Records the view on the saved history entry without copying the current
  // browsing selection into that entry's collection snapshot.
  const replaceArticleView = useCallback(
    (articleView: HtmlReaderView) => {
      // A navigation reaches browser history before React renders it. Start from
      // that entry so a just-resolved entryId or mimeType is not overwritten.
      const latest = (
        window.history.state as { usr?: NavigationState | null } | null
      )?.usr;
      const replacement: NavigationState = {
        ...(latest ??
          (location.state as NavigationState | null) ?? {
            collectionId: ALL_ENTITIES.id,
          }),
        articleView,
      };
      setSelection(
        (current) =>
          current && {
            location,
            state: { ...current.state, articleView },
            replacement,
          }
      );
      void navigate(`${location.pathname}${location.search}`, {
        replace: true,
        state: replacement,
      });
    },
    [location, navigate]
  );
  const value = useMemo(
    () => ({ state, selectCollectionState, replaceArticleView }),
    [state, selectCollectionState, replaceArticleView]
  );
  return (
    <NavigationContext.Provider value={value}>
      {children}
    </NavigationContext.Provider>
  );
}
