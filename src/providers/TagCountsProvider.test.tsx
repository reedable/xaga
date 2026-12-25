import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CountKind } from "../collectionFilter";
import type { Counts } from "../utils/collectionCounts";
import { useTagCounts } from "./TagCountsContext";
import { TagCountsProvider } from "./TagCountsProvider";

const platform = vi.hoisted(() => {
  const subscription = () => vi.fn().mockResolvedValue(() => {});
  return {
    countTags: vi.fn(),
    onUnreadChanged: subscription(),
    onEmbeddingsChanged: subscription(),
    onBookmarkChanged: subscription(),
    onAnnotationChanged: subscription(),
    onAnnotationReplaced: subscription(),
    onAnnotationRemoved: subscription(),
    onEntryTagsChanged: subscription(),
    onAnnotationTagsChanged: subscription(),
    onTagsChanged: subscription(),
  };
});
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
const filter = vi.hoisted(() => ({
  countKind: "saved" as CountKind | null,
  countAll: false,
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => filter,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let counts: ReadonlyMap<string, Counts> | undefined;
function Capture() {
  const value = useTagCounts();
  useEffect(() => {
    counts = value;
  }, [value]);
  return null;
}
let root: ReturnType<typeof createRoot>;
const render = (enabled = true) =>
  act(async () =>
    root.render(
      <TagCountsProvider enabled={enabled}>
        <Capture />
      </TagCountsProvider>
    )
  );

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  counts = undefined;
  filter.countKind = "saved";
  filter.countAll = false;
  platform.countTags.mockResolvedValue([
    { id: "research", unreadCount: 1, savedCount: 4 },
  ]);
  root = createRoot(document.createElement("div"));
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("counts every Tag in one request and again after a change", async () => {
  await render();
  expect(platform.countTags).toHaveBeenCalledOnce();
  expect(counts?.get("research")).toEqual({ unreadCount: 1, savedCount: 4 });

  platform.countTags.mockResolvedValue([]);
  await act(async () => {
    platform.onBookmarkChanged.mock.calls[0][0]({});
    platform.onUnreadChanged.mock.calls[0][0]([]);
    await vi.advanceTimersByTimeAsync(400);
  });
  expect(platform.countTags).toHaveBeenCalledTimes(2);
  expect(counts?.size).toBe(0);
});

it("counts under All", async () => {
  filter.countKind = null;
  filter.countAll = true;
  await render();
  expect(platform.countTags).toHaveBeenCalledOnce();
  expect(counts?.size).toBe(1);
});

it("makes no request under a library filter and keeps the last counts", async () => {
  await render();
  filter.countKind = "match";
  await render();
  expect(platform.countTags).toHaveBeenCalledOnce();
  expect(counts?.size).toBe(1);
});

it("makes no request while document indexing is unavailable", async () => {
  await render(false);
  expect(platform.countTags).not.toHaveBeenCalled();
  expect(counts).toBeUndefined();
});
