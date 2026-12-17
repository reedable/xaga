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
beforeEach(async () => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  counts = null;
  platform.getAllEntitiesCounts.mockResolvedValue({
    entryCount: 10,
    unreadCount: 3,
    savedCount: 4,
  });
  platform.onUnreadChanged.mockResolvedValue(() => {});
  platform.onEmbeddingsChanged.mockResolvedValue(() => {});
  root = createRoot(document.createElement("div"));
  await act(async () => {
    root.render(
      <AllEntitiesCountsProvider>
        <Capture />
      </AllEntitiesCountsProvider>
    );
  });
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
