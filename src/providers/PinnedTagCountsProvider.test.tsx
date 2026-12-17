import { act, useContext, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PinnedTagCountsContext } from "./PinnedTagCountsContext";
import { PinnedTagCountsProvider } from "./PinnedTagCountsProvider";

const pinState = vi.hoisted(() => ({
  pins: [] as import("../pins").PinTarget[],
}));
vi.mock("./PinsContext", () => ({ usePins: () => pinState }));
const platform = vi.hoisted(() => ({
  countTagSaved: vi.fn(),
  onEmbeddingsChanged: vi.fn().mockResolvedValue(() => {}),
  onBookmarkChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationReplaced: vi.fn().mockResolvedValue(() => {}),
  onAnnotationRemoved: vi.fn().mockResolvedValue(() => {}),
  onEntryTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onAnnotationTagsChanged: vi.fn().mockResolvedValue(() => {}),
  onTagsChanged: vi.fn().mockResolvedValue(() => {}),
}));
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let saved: ReadonlyMap<string, number>;
function Capture() {
  const value = useContext(PinnedTagCountsContext);
  useEffect(() => {
    saved = value.saved;
  }, [value]);
  return null;
}
let root: ReturnType<typeof createRoot>;
const render = (enabled = true) =>
  act(async () =>
    root.render(
      <PinnedTagCountsProvider enabled={enabled}>
        <Capture />
      </PinnedTagCountsProvider>
    )
  );

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  pinState.pins = [
    { type: "tag", id: "research" },
    { type: "tag", id: "reading" },
    { type: "feed", id: "feed" },
  ];
  platform.countTagSaved.mockImplementation(
    async (_signal: AbortSignal, ids: string[]) =>
      ids[0] === "research" ? 4 : 0
  );
  root = createRoot(document.createElement("div"));
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("counts each pinned Tag on its own and ignores other pins", async () => {
  await render();

  expect(platform.countTagSaved).toHaveBeenCalledTimes(2);
  expect(platform.countTagSaved).toHaveBeenCalledWith(expect.anything(), [
    "research",
  ]);
  expect([...saved]).toEqual([
    ["research", 4],
    ["reading", 0],
  ]);
});

it("counts again when a Saved state changes", async () => {
  await render();
  platform.countTagSaved.mockImplementation(async () => 7);

  await act(async () => {
    platform.onBookmarkChanged.mock.calls[0][0]({});
    await vi.advanceTimersByTimeAsync(400);
  });

  expect(saved.get("research")).toBe(7);
});

it("makes no request while document indexing is unavailable", async () => {
  await render(false);

  expect(platform.countTagSaved).not.toHaveBeenCalled();
  expect(saved.size).toBe(0);
});
