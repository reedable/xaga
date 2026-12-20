import type { CountKind } from "../collectionFilter";
import sortByTitle from "./sortByTitle";

export type Counts = { unreadCount: number; savedCount: number };

/** `countPending` marks counts that have not been read yet. Both are then zero. */
export type Counted = Counts & {
  countPending?: boolean;
  /** Set while a library filter applies and its matches have been read. */
  matchCount?: number;
};

/** Undefined when no count applies, or when it has not been read yet. */
export function readCount(
  collection: Counted,
  kind: CountKind | null
): number | undefined {
  if (!kind) return undefined;
  if (kind === "match") return collection.matchCount;
  if (collection.countPending) return undefined;
  return kind === "unread" ? collection.unreadCount : collection.savedCount;
}

/** Whether the filter keeps a Collection. One whose count is not known stays visible. */
export function matchesCount(
  collection: Counted,
  kind: CountKind | null
): boolean {
  return readCount(collection, kind) !== 0;
}

/** Looks up a Collection's counts. `counts` is undefined until it has been read. */
export function findCounts(
  counts: ReadonlyMap<string, Counts> | undefined,
  id: string
): Counted {
  const found = counts?.get(id);
  return {
    unreadCount: found?.unreadCount ?? 0,
    savedCount: found?.savedCount ?? 0,
    countPending: !counts,
  };
}

/** Highest count first, then name. Without a count, name only. */
export function sortCollections<T extends Counted & { title: string }>(
  collections: T[],
  kind: CountKind | null
): T[] {
  return [...collections].sort(
    (a, b) =>
      (readCount(b, kind) ?? 0) - (readCount(a, kind) ?? 0) || sortByTitle(a, b)
  );
}
