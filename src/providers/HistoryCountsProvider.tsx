import { useCallback, useMemo, type ReactNode } from "react";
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

/** Counts every listed or pinned History period in one request. */
export function HistoryCountsProvider({
  children,
  enabled = true,
}: {
  children: ReactNode;
  enabled?: boolean;
}) {
  const history = useHistoryNavigation();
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
        new Date().toISOString()
      );
      return new Map(
        periods.map((period, index) => [historyPeriodId(period), counts[index]])
      );
    },
    [periodIds, revision]
  );
  const counts = useIndexCounts(read, active);
  return (
    <HistoryCountsContext.Provider value={active ? counts : undefined}>
      {children}
    </HistoryCountsContext.Provider>
  );
}
