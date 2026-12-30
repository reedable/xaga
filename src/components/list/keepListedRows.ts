import type { ManagedEntity } from "../../types";

/**
 * Adds to a list that was read again the rows that it no longer has, so a
 * background change does not remove what the user is working with. Each one
 * follows the row it followed before, and any newer rows that joined there.
 */
export function keepListedRows(
  previous: ManagedEntity[],
  next: ManagedEntity[],
  /** When the row is dated, in a list ordered newest first. Otherwise NaN. */
  timeOf: (row: ManagedEntity) => number
): ManagedEntity[] {
  const indexes = new Map(next.map(({ id }, index) => [id, index]));
  const kept = new Map<number, ManagedEntity[]>();
  let anchor = -1;
  for (const row of previous) {
    const index = indexes.get(row.id);
    if (index !== undefined) {
      anchor = index;
      continue;
    }
    while (anchor + 1 < next.length && timeOf(next[anchor + 1]) > timeOf(row))
      anchor += 1;
    kept.set(anchor, [...(kept.get(anchor) ?? []), row]);
  }
  if (!kept.size) return next;
  return [
    ...(kept.get(-1) ?? []),
    ...next.flatMap((row, index) => [row, ...(kept.get(index) ?? [])]),
  ];
}
