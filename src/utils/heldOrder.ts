import type { CountKind } from "../collectionFilter";
import { readCount, type Counted, type HeldPlace } from "./collectionCounts";

/**
 * The places that Collections took when the user chose the current filter, by
 * section. Another filter starts a new one.
 */
export type HeldOrder = {
  /** Until then, places follow the counts. Zero once a change was made. */
  settlesAt: number;
  sections: Map<
    string,
    { existing: ReadonlySet<string>; places: Map<string, HeldPlace> }
  >;
};

/**
 * Counts are read again a moment after a change. A filter chosen right after one
 * would keep the outdated order, so its places follow the counts for a second.
 */
export function startHeldOrder(): HeldOrder {
  return { settlesAt: Date.now() + 1000, sections: new Map() };
}

/**
 * Gives each Collection the place it took when its count was first read, so later
 * counts do not move, hide, or add it. Rendering again with the same counts gives
 * the same result.
 */
export function holdPlaces<T extends Counted & { title: string }>(
  order: HeldOrder,
  section: string,
  collections: T[],
  idOf: (collection: T) => string,
  kind: CountKind | null
): T[] {
  if (!kind) return collections;
  let held = order.sections.get(section);
  if (!held) {
    held = { existing: new Set(collections.map(idOf)), places: new Map() };
    order.sections.set(section, held);
  }
  const { existing, places } = held;
  const settling = Date.now() < order.settlesAt;
  return collections.map((collection) => {
    const id = idOf(collection);
    let place = places.get(id);
    if (!place || settling) {
      const count = readCount(collection, kind);
      // A new Collection can be listed before its items are counted.
      if (count === undefined || (count === 0 && !existing.has(id)))
        return place ? { ...collection, held: place } : collection;
      place = { count, title: collection.title };
      places.set(id, place);
    }
    return { ...collection, held: place };
  });
}
