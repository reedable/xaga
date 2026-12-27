import { useEffect, useRef, useState } from "react";
import { usePlatform } from "../platform/Platform";
import { useResolvedFavorites } from "../hooks/useResolvedFavorites";
import { useErrorSink } from "../hooks/useErrorSink";
import useRouter from "../hooks/useRouter";
import { ALL_ENTITIES } from "../collections";
import {
  favoriteKey,
  type FavoriteTarget,
  type FavoriteMenuItem,
} from "../favorites";
import {
  favoriteReference,
  type ResolvedFavoriteNode,
} from "../utils/projectFavoriteTree";
import MissingFavoriteDialog from "./sidebar/MissingFavoriteDialog";

/** Lives outside the collapsible sidebar so native navigation is always available. */
export default function FavoritesMenu() {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { targets, missing, pending, hierarchy } = useResolvedFavorites();
  const { selectCollection, selectFavorite } = useRouter();
  const [unavailable, setUnavailable] = useState<FavoriteTarget | null>(null);
  const current = useRef({
    targets,
    missing,
    pending,
    selectCollection,
    selectFavorite,
  });
  useEffect(() => {
    current.current = {
      targets,
      missing,
      pending,
      selectCollection,
      selectFavorite,
    };
  }, [targets, missing, pending, selectCollection, selectFavorite]);
  const keys = useRef(new Map<string, string>());
  const queue = useRef(Promise.resolve());

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    void platform
      .onFavoriteMenuSelected((key) => {
        if (!active) return;
        const state = current.current;
        if (key === "all") {
          state.selectCollection(ALL_ENTITIES);
          return;
        }
        const identity = keys.current.get(key);
        if (!identity) return;
        const target = state.targets.find(
          (target) => favoriteKey(favoriteReference(target)) === identity
        );
        if (target) {
          state.selectFavorite(target);
        } else {
          const target = state.missing.find(
            (target) => favoriteKey(target) === identity
          );
          if (target && !state.pending(target)) setUnavailable(target);
        }
      })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch(pushError);
    return () => {
      active = false;
      stop?.();
    };
  }, [platform, pushError]);

  useEffect(() => {
    // A new projection gets fresh keys: delayed clicks cannot select another item
    // after a reorder, removal, or library transition.
    const generation = crypto.randomUUID();
    const nodes = hierarchy;
    const identities = new Map<string, string>();
    let index = 0;
    const project = (nodes: ResolvedFavoriteNode[]): FavoriteMenuItem[] =>
      nodes.map((node) => {
        const key = `${generation}:${index++}`;
        if (node.children)
          return {
            key,
            title: node.title,
            enabled: true,
            children: project(node.children),
          };
        identities.set(key, favoriteKey(node.reference));
        return { key, title: node.title, enabled: !node.pending };
      });
    const items = project(nodes);
    keys.current = identities;
    let active = true;
    // Serialize IPC updates and skip projections superseded before they start.
    queue.current = queue.current
      .then(async () => {
        if (active) await platform.setFavoritesMenu(items);
      })
      .catch(pushError);
    return () => {
      active = false;
    };
  }, [platform, targets, missing, pending, hierarchy, pushError]);

  return (
    unavailable && (
      <MissingFavoriteDialog
        key={favoriteKey(unavailable)}
        target={unavailable}
        open
        onClose={() => setUnavailable(null)}
      />
    )
  );
}
