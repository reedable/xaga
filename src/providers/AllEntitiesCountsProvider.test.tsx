import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAllEntitiesCounts } from "../hooks/useAllEntitiesCounts";
import { AllEntitiesCountsProvider } from "./AllEntitiesCountsProvider";
import type { AllEntitiesCounts } from "../types";

const platform = vi.hoisted(() => ({
  getAllEntitiesCounts: vi.fn(),
  onUnreadChanged: vi.fn(),
  onEmbeddingsChanged: vi.fn(),
  onBookmarkChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationReplaced: vi.fn().mockResolvedValue(() => {}),
  onAnnotationRemoved: vi.fn().mockResolvedValue(() => {}),
  onEntryTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onTagsChanged: vi.fn().mockResolvedValue(() => {}),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
const mocks = vi.hoisted(() => ({
  sink: { pushError: vi.fn() },
  index: { state: "ready" } as { state: string },
}));
vi.mock("./IndexStatusContext", () => ({
  useIndexStatus: () => mocks.index,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let counts: AllEntitiesCounts | null = null;
function Capture() {
  const value = useAllEntitiesCounts();
  useEffect(() => {
    counts = value;
  }, [value]);
  return null;
}

let root: ReturnType<typeof createRoot>;
async function render() {
  await act(async () => {
    root.render(
      <AllEntitiesCountsProvider>
        <Capture />
      </AllEntitiesCountsProvider>
    );
  });
}
beforeEach(async () => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  counts = null;
  mocks.index = { state: "ready" };
  platform.getAllEntitiesCounts.mockResolvedValue({
    entryCount: 10,
    unreadCount: 3,
    savedCount: 4,
  });
  platform.onUnreadChanged.mockResolvedValue(() => {});
  platform.onEmbeddingsChanged.mockResolvedValue(() => {});
  root = createRoot(document.createElement("div"));
  await render();
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("loads counts when mounted", () => {
  expect(counts).toEqual({ entryCount: 10, unreadCount: 3, savedCount: 4 });
  expect(platform.getAllEntitiesCounts).toHaveBeenCalledOnce();
});

it("coalesces unread, Saved and embedding changes into one refresh", async () => {
  const unreadChanged = platform.onUnreadChanged.mock.calls[0][0];
  const embeddingsChanged = platform.onEmbeddingsChanged.mock.calls[0][0];

  await act(async () => {
    unreadChanged({});
    embeddingsChanged();
    platform.onBookmarkChanged.mock.calls[0][0]({});
    await vi.advanceTimersByTimeAsync(400);
  });

  expect(platform.getAllEntitiesCounts).toHaveBeenCalledTimes(2);
});

it("keeps counts unknown until the index is ready, then loads them", async () => {
  mocks.index = { state: "failed" };
  await render();
  expect(counts).toBeNull();

  mocks.index = { state: "ready" };
  await render();
  expect(counts).toEqual({ entryCount: 10, unreadCount: 3, savedCount: 4 });
});

it("keeps the last counts and reports the error when a read fails", async () => {
  const failure = new Error("fixture read failure");
  platform.getAllEntitiesCounts.mockRejectedValue(failure);
  await act(async () => {
    platform.onEmbeddingsChanged.mock.calls[0][0]();
    await vi.advanceTimersByTimeAsync(400);
  });
  expect(counts).toEqual({ entryCount: 10, unreadCount: 3, savedCount: 4 });
  expect(mocks.sink.pushError).toHaveBeenCalledWith(failure, "index-read");
});
