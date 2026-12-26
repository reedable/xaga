import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TopicsProvider } from "./TopicsProvider";

const mocks = vi.hoisted(() => ({ index: "preparing" }));
const platform = vi.hoisted(() => ({
  listTopics: vi.fn(),
  onUnreadChanged: vi.fn().mockResolvedValue(() => {}),
  onEmbeddingsChanged: vi.fn().mockResolvedValue(() => {}),
  onBookmarkChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationReplaced: vi.fn().mockResolvedValue(() => {}),
  onAnnotationRemoved: vi.fn().mockResolvedValue(() => {}),
  onEntryTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onTagsChanged: vi.fn().mockResolvedValue(() => {}),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../providers/IndexStatusContext", () => ({
  useIndexStatus: () => ({ state: mocks.index }),
}));
vi.mock("../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: vi.fn() }),
}));
vi.mock("./FavoritesContext", () => ({
  useFavorites: () => ({ favorites: [], setFavorite: vi.fn() }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
beforeEach(async () => {
  vi.useFakeTimers();
  mocks.index = "ready";
  platform.listTopics.mockResolvedValue([]);
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(<TopicsProvider>{null}</TopicsProvider>));
  platform.listTopics.mockClear();
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it.each([
  "onUnreadChanged",
  "onBookmarkChanged",
  "onAnnotationChanged",
  "onAnnotationReplaced",
  "onAnnotationRemoved",
  "onEntryTagsChanged",
  "onAnnotationTagsChanged",
  "onTagsChanged",
] as const)("lists the Topics again after %s", async (event) => {
  await act(async () => {
    platform[event].mock.calls[0][0]({});
    await vi.advanceTimersByTimeAsync(1000);
  });

  expect(platform.listTopics).toHaveBeenCalledTimes(1);
});

it("lists the Topics again when the index can or can no longer be read", async () => {
  for (const [index, calls] of [
    ["ready", 0],
    ["preparing", 1],
    ["failed", 1],
    ["ready", 2],
  ] as const) {
    mocks.index = index;
    await act(async () => root.render(<TopicsProvider>{null}</TopicsProvider>));
    expect(platform.listTopics).toHaveBeenCalledTimes(calls);
  }
});
