import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CountKind } from "../collectionFilter";
import type { FavoriteTarget } from "../favorites";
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
    favorites: [] as FavoriteTarget[],
    filter: { countKind: null, countAll: true } as {
      countKind: CountKind | null;
      countAll: boolean;
    },
  };
});
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => mocks.filter,
}));
vi.mock("./HistoryNavigationContext", () => ({
  useHistoryNavigation: () => mocks.history,
}));
vi.mock("./FavoritesContext", () => ({
  useFavorites: () => ({ favorites: mocks.favorites }),
}));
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
  mocks.filter = { countKind: null, countAll: true };
  mocks.favorites = [
    { type: "history", id: "2024" },
    { type: "history", id: "today" },
    { type: "feed", id: "feed" },
  ];
  mocks.platform.countHistoryEntries.mockImplementation(
    async (_signal: AbortSignal, periods: HistoryPeriod[]) =>
      periods.map((_period, index) => index)
  );
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("counts each listed or favorited period once, in one request", async () => {
  await render();
  expect(mocks.platform.countHistoryEntries).toHaveBeenCalledOnce();
  expect([...counts!].map(([id, { entryCount }]) => [id, entryCount])).toEqual([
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

it("counts for the All, Saved, or Unread choice, and shows only that choice's counts", async () => {
  const { countHistoryEntries } = mocks.platform;
  await render();
  expect(countHistoryEntries.mock.lastCall![3]).toBe("all");

  // Until the Saved counts arrive, the All counts are not shown in their place.
  let finish = (_counts: number[]) => {};
  countHistoryEntries.mockReturnValueOnce(
    new Promise<number[]>((resolve) => (finish = resolve))
  );
  mocks.filter = { countKind: "saved", countAll: false };
  await render();
  expect(countHistoryEntries.mock.lastCall![3]).toBe("saved");
  expect(counts).toBeUndefined();
  await act(async () => finish([7, 0, 0, 0, 0, 0]));
  expect(counts!.get("today")!.savedCount).toBe(7);

  mocks.filter = { countKind: "unread", countAll: false };
  await render();
  expect(countHistoryEntries.mock.lastCall![3]).toBe("unread");
  expect(counts!.get("lastSevenDays")).toEqual({
    entryCount: 0,
    unreadCount: 1,
    savedCount: 0,
  });

  // A library filter shows matches instead, so nothing is counted.
  mocks.filter = { countKind: "match", countAll: false };
  await render();
  expect(counts).toBeUndefined();
  expect(countHistoryEntries).toHaveBeenCalledTimes(3);
});
