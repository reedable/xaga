import { useCallback, useMemo, type ReactNode } from "react";
import { useCollectionFilter } from "../hooks/useCollectionFilter";
import { useIndexCounts } from "../hooks/useIndexCounts";
import type { Platform } from "../platform/Platform";
import {
  historyPeriodFromId,
  historyPeriodId,
  standardHistoryPeriods,
  type HistoryPeriod,
} from "../readingHistory";
import { useHistoryNavigation } from "./HistoryNavigationContext";
import { HistoryCountsContext } from "./HistoryCountsContext";
import { useFavorites } from "./FavoritesContext";

const COUNT_FIELDS = {
  all: "entryCount",
  unread: "unreadCount",
  saved: "savedCount",
} as const;

/**
 * Counts every listed or favorited History period in one request, for the All, Unread,
 * or Saved choice.
 */
export function HistoryCountsProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const history = useHistoryNavigation();
  const { countKind, countAll } = useCollectionFilter();
  const kind = countAll
    ? "all"
    : countKind === "unread" || countKind === "saved"
      ? countKind
      : undefined;
  const active = enabled && (history?.enabled ?? false);
  const years = history?.years;
  const { favorites } = useFavorites();
  const periodIds = useMemo(
    () =>
      JSON.stringify([
        ...new Set([
          ...standardHistoryPeriods.map(historyPeriodId),
          ...(years ?? []).map(String),
          ...favorites.flatMap((favorite) =>
            favorite.type === "history" ? [favorite.id] : []
          ),
        ]),
      ]),
    [years, favorites]
  );
  // A visit or a cleared History changes the revision, which starts a new read.
  const revision = history?.visitRevision;
  const read = useCallback(
    async (platform: Platform, signal: AbortSignal) => {
      void revision;
      if (!kind) return undefined;
      const periods = (JSON.parse(periodIds) as string[]).flatMap(
        (id): HistoryPeriod[] => {
          const period = historyPeriodFromId(id);
          return period ? [period] : [];
        }
      );
      const counts = await platform.countHistoryEntries(
        signal,
        periods,
        new Date().toISOString(),
        kind
      );
      const none = { entryCount: 0, unreadCount: 0, savedCount: 0 };
      const field = COUNT_FIELDS[kind];
      return {
        kind,
        counts: new Map(
          periods.map((period, index) => [
            historyPeriodId(period),
            { ...none, [field]: counts[index] },
          ])
        ),
      };
    },
    [kind, periodIds, revision]
  );
  const result = useIndexCounts(read, active && kind !== undefined);
  // The counts of another choice say nothing about this one.
  const counts =
    active && kind && result?.kind === kind ? result.counts : undefined;
  return (
    <HistoryCountsContext.Provider value={counts}>
      {children}
    </HistoryCountsContext.Provider>
  );
}
