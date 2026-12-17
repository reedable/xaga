import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { PinTarget } from "../pins";
import type { HistoryPeriod } from "../readingHistory";
import type { Counts } from "../utils/collectionCounts";
import { useHistoryCounts } from "./HistoryCountsContext";
import { HistoryCountsProvider } from "./HistoryCountsProvider";

const mocks = vi.hoisted(() => {
  const subscription = () => vi.fn().mockResolvedValue(() => {});
  return {
    platform: {
      countHistoryEntries: vi.fn(),
      onUnreadChanged: subscription(),
      onEmbeddingsChanged: subscription(),
      onBookmarkChanged: subscription(),
      onAnnotationChanged: subscription(),
      onAnnotationReplaced: subscription(),
      onAnnotationRemoved: subscription(),
      onEntryTagsChanged: subscription(),
      onAnnotationTagsChanged: subscription(),
      onTagsChanged: subscription(),
    },
    sink: { pushError: vi.fn() },
    history: { enabled: true, years: [2025], visitRevision: 0 },
    pins: [] as PinTarget[],
  };
});
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: "unread" }),
}));
vi.mock("./HistoryNavigationContext", () => ({
  useHistoryNavigation: () => mocks.history,
}));
vi.mock("./PinsContext", () => ({ usePins: () => ({ pins: mocks.pins }) }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let counts: ReadonlyMap<string, Counts> | undefined;
function Capture() {
  const value = useHistoryCounts();
  useEffect(() => {
    counts = value;
  }, [value]);
  return null;
}
let root: ReturnType<typeof createRoot>;
const render = () =>
  act(async () =>
    root.render(
      <HistoryCountsProvider>
        <Capture />
      </HistoryCountsProvider>
    )
  );

beforeEach(() => {
  vi.clearAllMocks();
  counts = undefined;
  mocks.history = { enabled: true, years: [2025], visitRevision: 0 };
  mocks.pins = [
    { type: "history", id: "2024" },
    { type: "history", id: "today" },
    { type: "feed", id: "feed" },
  ];
  mocks.platform.countHistoryEntries.mockImplementation(
    async (_signal: AbortSignal, periods: HistoryPeriod[]) =>
      periods.map((_period, index) => ({ unreadCount: index, savedCount: 0 }))
  );
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("counts each listed or pinned period once, in one request", async () => {
  await render();
  expect(mocks.platform.countHistoryEntries).toHaveBeenCalledOnce();
  expect(
    [...counts!].map(([id, { unreadCount }]) => [id, unreadCount])
  ).toEqual([
    ["today", 0],
    ["lastSevenDays", 1],
    ["lastThirtyDays", 2],
    ["yearToDate", 3],
    ["2025", 4],
    ["2024", 5],
  ]);
});

it("counts again after a visit and drops the counts when History is off", async () => {
  await render();
  mocks.history = { ...mocks.history, visitRevision: 1 };
  await render();
  expect(mocks.platform.countHistoryEntries).toHaveBeenCalledTimes(2);
  mocks.history = { ...mocks.history, enabled: false };
  await render();
  expect(counts).toBeUndefined();
  expect(mocks.platform.countHistoryEntries).toHaveBeenCalledTimes(2);
});
