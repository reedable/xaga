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
import { usePins } from "./PinsContext";

/**
 * Counts every listed or pinned History period in one request, under All and Saved.
 * Unread has no counts: they would need the read state of every visited article.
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
  const kind = countAll ? "all" : countKind === "saved" ? "saved" : undefined;
  const active = enabled && (history?.enabled ?? false);
  const years = history?.years;
  const { pins } = usePins();
  const periodIds = useMemo(
    () =>
      JSON.stringify([
        ...new Set([
          ...standardHistoryPeriods.map(historyPeriodId),
          ...(years ?? []).map(String),
          ...pins.flatMap((pin) => (pin.type === "history" ? [pin.id] : [])),
        ]),
      ]),
    [years, pins]
  );
  // A visit or a cleared History changes the revision, which starts a new read.
  const revision = history?.visitRevision;
  const read = useCallback(
    async (platform: Platform, signal: AbortSignal) => {
      void revision;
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
        kind === "saved"
      );
      const none = { entryCount: 0, unreadCount: 0, savedCount: 0 };
      const field = kind === "saved" ? "savedCount" : "entryCount";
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
