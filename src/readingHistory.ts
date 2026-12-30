import type {
  Collection,
  Countable,
  Entry,
  HtmlReaderView,
  NavigationState,
} from "./types";
import type { CountKind } from "./collectionFilter";
import {
  findCounts,
  matchesCount,
  type Counted,
  type Counts,
} from "./utils/collectionCounts";

export type HistoryPeriod =
  | { type: "today" | "lastSevenDays" | "lastThirtyDays" | "yearToDate" }
  | { type: "year"; year: number };

export const standardHistoryPeriods: HistoryPeriod[] = [
  { type: "today" },
  { type: "lastSevenDays" },
  { type: "lastThirtyDays" },
  { type: "yearToDate" },
];

export type HistoryCollection = Collection &
  Countable & {
    readonly __kind: "history";
    historyPeriod: HistoryPeriod;
  };

const collectionIdPrefix = "history:";

/** The Collection ID of the period that `favorites.yaml` calls `periodId`. */
export const historyCollectionId = (periodId: string) =>
  collectionIdPrefix + periodId;

export function historyPeriodId(period: HistoryPeriod): string {
  return period.type === "year" ? String(period.year) : period.type;
}

export function historyPeriodFromId(id: string): HistoryPeriod | undefined {
  const period = standardHistoryPeriods.find((value) => value.type === id);
  if (period) return period;
  const year = Number(id);
  if (
    Number.isInteger(year) &&
    year >= 1 &&
    year <= 9999 &&
    String(year) === id
  )
    return { type: "year", year };
}

/** The period that a History Collection covers, or undefined for another Collection. */
export function historyPeriodOf(
  collectionId: string | undefined
): HistoryPeriod | undefined {
  return collectionId?.startsWith(collectionIdPrefix)
    ? historyPeriodFromId(collectionId.slice(collectionIdPrefix.length))
    : undefined;
}

export function historyCollection(
  period: HistoryPeriod,
  counts?: ReadonlyMap<string, Counts>
): HistoryCollection {
  const id = historyPeriodId(period);
  const titles = {
    today: "Today",
    lastSevenDays: "Last 7 Days",
    lastThirtyDays: "Last 30 Days",
    yearToDate: "YTD",
  };
  return {
    __kind: "history",
    id: historyCollectionId(id),
    historyPeriod: period,
    title: period.type === "year" ? String(period.year) : titles[period.type],
    entryCount: 0,
    // A period that first appears after the last read has no counts yet.
    ...findCounts(counts?.has(id) ? counts : undefined, id),
  };
}

/** Whether the filter keeps a period. Unread keeps every period, even an empty one. */
export function matchesHistoryCount(
  collection: Counted,
  kind: CountKind | null,
  matches = matchesCount
): boolean {
  return kind === "unread" || matches(collection, kind);
}

type SavedRoute = Omit<
  NavigationState,
  | "url"
  | "mimeType"
  | "entryResourceReference"
  | "tagSelectionRevision"
  | "openingRevision"
  | "openingOrigin"
  | "localHistoryReplay"
  | "savedArticleOnly"
>;
/** Where the user was, as saved. Null: the destination has none. */
export type HistoryDestination = {
  [K in keyof SavedRoute]-?: SavedRoute[K] | null;
} & { openedFromHistory: boolean };
export type HistoryNavigationPosition = { current: number; last: number };
export type HistoryNavigationResult = HistoryNavigationPosition & {
  /** The visit the edit recorded. */
  visitedAt: string | null;
};
/** An article in a History Collection, with the visit that places it there. */
export type VisitedEntry = {
  entry: Entry;
  visitedAt: string;
  /** Null: the visit has no recorded view, so use the current default. */
  articleView: HtmlReaderView | null;
};
export type HistoryNavigationEdit =
  | {
      action: "save";
      destination: HistoryDestination;
      replace: boolean;
      recordVisit?: boolean;
    }
  | { action: "move"; index: number };
export type SavedHistoryDestination = {
  index: number;
  route: HistoryDestination;
  url: string | null;
};
