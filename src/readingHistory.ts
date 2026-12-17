import type { Entry, NavigationState, Shortcut } from "./types";

export type HistoryPeriod =
  | { type: "today" | "lastSevenDays" | "lastThirtyDays" | "yearToDate" }
  | { type: "year"; year: number };

export type HistoryPosition = { entryId: string; visitedAt: string };

export type HistoryPage = { entries: Entry[]; next: HistoryPosition | null };

export const standardHistoryPeriods: HistoryPeriod[] = [
  { type: "today" },
  { type: "lastSevenDays" },
  { type: "lastThirtyDays" },
  { type: "yearToDate" },
];

export type HistoryCollection = Shortcut & {
  __kind: "history";
  historyPeriod: HistoryPeriod;
};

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

export function historyCollection(period: HistoryPeriod): HistoryCollection {
  const titles = {
    today: "Today",
    lastSevenDays: "Last 7 days",
    lastThirtyDays: "Last 30 days",
    yearToDate: "YTD",
  };
  return {
    __kind: "history",
    id: `history:${historyPeriodId(period)}`,
    historyPeriod: period,
    title: period.type === "year" ? String(period.year) : titles[period.type],
    createdAt: new Date(0).toISOString(),
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
    filter: "all",
  };
}

export type HistoryDestination = Omit<
  NavigationState,
  | "url"
  | "mimeType"
  | "tagSelectionRevision"
  | "openingRevision"
  | "openingOrigin"
  | "localHistoryReplay"
  | "savedArticleOnly"
> & { openedFromHistory: boolean };
export type HistoryNavigationPosition = { current: number; last: number };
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
