import { useMemo } from "react";
import type { Counted } from "../utils/collectionCounts";
import { holdPlaces } from "../utils/heldOrder";
import { useCollectionFilter } from "./useCollectionFilter";

/** Keeps the Collections of a section in place until the user changes the filter. */
export function useHeldPlaces<
  T extends Counted & { id: string; title: string },
>(section: string, collections: T[], hasLoaded = true): T[] {
  const { countKind, heldOrder } = useCollectionFilter();
  return useMemo(
    () =>
      hasLoaded
        ? holdPlaces(heldOrder, section, collections, ({ id }) => id, countKind)
        : collections,
    [heldOrder, section, collections, hasLoaded, countKind]
  );
}
