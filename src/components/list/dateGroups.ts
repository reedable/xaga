import type { TopicSort } from "../../types";
import { localDayKey } from "../../utils/localDay";

export type DateGroup = {
  /** Local calendar day as `YYYY-MM-DD`, or `undated`. */
  key: string;
  label: string;
  count: number;
};

export const undatedLabel = "Undated";

type GroupingScope = {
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
  article,
  trash,
  topic,
  topicSort,
}: GroupingScope): boolean {
  if (article || trash) return false;
  return !topic || topicSort !== "similarity";
}

function dayLabel(date: Date, now: Date) {
  return date.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
  });
}

/** The day of a visit or an import: `Today`, `Yesterday`, or else its calendar date. */
function listedDayLabel(date: Date, now: Date) {
  const key = localDayKey(date);
  if (key === localDayKey(now)) return "Today";
  const yesterday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() - 1
  );
  return key === localDayKey(yesterday) ? "Yesterday" : dayLabel(date, now);
}

/**
 * Splits rows, in their current order, into runs that share a local calendar
 * day. The effective date orders the rows, so each day is one run and rows
 * without a usable date form the final run. Order and membership are unchanged.
 */
export function groupByLocalDay<T>(
  rows: readonly T[],
  dateOf: (row: T) => Date | null | undefined,
  now = new Date(),
  labelOf = dayLabel
): DateGroup[] {
  const groups: DateGroup[] = [];
  for (const row of rows) {
    const date = dateOf(row);
    const valid = date && !isNaN(date.getTime()) ? date : undefined;
    const key = valid ? localDayKey(valid) : "undated";
    const last = groups.at(-1);
    if (last?.key === key) last.count += 1;
    else
      groups.push({
        key,
        label: valid ? labelOf(valid, now) : undatedLabel,
        count: 1,
      });
  }
  return groups;
}

/**
 * Groups the rows of a History Collection or of Imported by the day of the visit
 * or import that lists each one. Returns undefined while any row has no known
 * date, such as rows of the previous list that stay displayed until this one loads.
 */
export function groupByListedDay<T>(
  rows: readonly T[],
  listedAtOf: (row: T) => string | undefined,
  now = new Date()
): DateGroup[] | undefined {
  if (!rows.every(listedAtOf)) return undefined;
  return groupByLocalDay(
    rows,
    (row) => new Date(listedAtOf(row)!),
    now,
    listedDayLabel
  );
}
