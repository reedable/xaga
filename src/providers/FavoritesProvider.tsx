import { onArticleMoved, onTrashEmptied } from "../events/trash";
import { subscribe } from "../hooks/useEvents";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import {
  useEffect,
  useState,
  useCallback,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "../hooks/useErrorSink";
import {
  favoriteTargets,
  type FavoriteTarget,
  type FavoriteNode,
  type FavoriteEdit,
  type FavoritePlacement,
} from "../favorites";
import { FavoritesContext } from "./FavoritesContext";

export default function FavoritesProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { pushError } = useErrorSink();
  const [tree, setFavorites] = useState<FavoriteNode[]>();
  const favorites = useMemo(
    () => (indexing ? favoriteTargets(tree ?? []) : []),
    [indexing, tree]
  );
  const requests = useRef({ generation: 0, active: false });
  const controller = useRef(new AbortController());
  const refresh = useCallback(async () => {
    const request = ++requests.current.generation;
    const result = await platform.listFavorites(controller.current.signal);
    if (requests.current.active && request === requests.current.generation)
      setFavorites(result);
  }, [platform]);
  useEffect(() => {
    if (!indexing) return;
    const state = requests.current;
    state.active = true;
    let active = true;
    let stop: (() => void) | undefined;
    void (async () => {
      stop = await platform.onFavoriteChanged(() => {
        if (active) void refresh().catch(pushError);
      });
      if (!active) {
        stop();
        return;
      }
      await refresh();
    })().catch((error) => {
      if (active) pushError(error);
    });
    // A tag merge replaces its favorites as its last step, before the merge retires.
    const stopTags = subscribe(() =>
      platform.onTagsChanged(() => {
        if (active) void refresh().catch(pushError);
      })
    );
    const stopTrash = onArticleMoved(() => void refresh().catch(pushError));
    const stopEmpty = onTrashEmptied(() => void refresh().catch(pushError));
    return () => {
      active = false;
      state.active = false;
      ++state.generation;
      stop?.();
      stopTags();
      stopTrash();
      stopEmpty();
    };
  }, [indexing, platform, refresh, pushError]);
  const setFavorite = useCallback(
    async (
      target: FavoriteTarget,
      favorited: boolean,
      placement?: FavoritePlacement
    ) => {
      // Removing a Smart Folder favorite removes the folder with it.
      if (target.type === "smart-folder" && !favorited)
        await platform.editSmartFolder({ action: "delete", id: target.id });
      else if (placement)
        await platform.setFavorite(target, favorited, placement);
      else await platform.setFavorite(target, favorited);
      await refresh().catch(pushError);
    },
    [platform, refresh, pushError]
  );
  const organizeFavorites = useCallback(
    async (edit: FavoriteEdit) => {
      await platform.organizeFavorites(edit);
      await refresh();
    },
    [platform, refresh]
  );
  const value = useMemo(
    () => ({
      favorites,
      tree: indexing ? (tree ?? []) : [],
      hasLoaded: tree !== undefined,
      setFavorite,
      organizeFavorites,
      refreshFavorites: refresh,
    }),
    [indexing, favorites, tree, setFavorite, organizeFavorites, refresh]
  );
  return (
    <FavoritesContext.Provider value={value}>
      {children}
    </FavoritesContext.Provider>
  );
}
