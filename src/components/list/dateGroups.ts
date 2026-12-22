import type { TopicSort } from "../../types";

export type DateGroup = {
  /** Local calendar day as `YYYY-MM-DD`, or `undated`. */
  key: string;
  label: string;
  count: number;
};

export const undatedLabel = "Undated";

type GroupingScope = {
  /** Reading History lists follow visit order. */
  history?: boolean;
  /** An article's items follow passage order. */
  article?: boolean;
  trash?: boolean;
  topic?: boolean;
  topicSort?: TopicSort;
};

/**
 * Whether the list is ordered newest first by effective date, so date groups
 * describe it. Relevance-ranked Topics and the other orderings keep their
 * ungrouped presentation.
 */
export function isDateOrdered({
  history,
  article,
  trash,
  topic,
  topicSort,
}: GroupingScope): boolean {
  if (history || article || trash) return false;
  return !topic || topicSort !== "similarity";
}

function dayKey(date: Date) {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

function dayLabel(date: Date, now: Date) {
  return date.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
  });
}

/**
 * Splits rows, in their current order, into runs that share a local calendar
 * day. The effective date orders the rows, so each day is one run and rows
 * without a usable date form the final run. Order and membership are unchanged.
 */
export function groupByLocalDay<T>(
  rows: readonly T[],
  dateOf: (row: T) => Date | null | undefined,
  now = new Date()
): DateGroup[] {
  const groups: DateGroup[] = [];
  for (const row of rows) {
    const date = dateOf(row);
    const valid = date && !isNaN(date.getTime()) ? date : undefined;
    const key = valid ? dayKey(valid) : "undated";
    const last = groups.at(-1);
    if (last?.key === key) last.count += 1;
    else
      groups.push({
        key,
        label: valid ? dayLabel(valid, now) : undatedLabel,
        count: 1,
      });
  }
  return groups;
}
