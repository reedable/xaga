import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CollectionFilter } from "../collectionFilter";
import { CollectionFilterProvider } from "../providers/CollectionFilterProvider";
import { useCollectionFilter } from "./useCollectionFilter";

const mocks = vi.hoisted(() => ({
  index: "ready",
  setCollectionFilterMenu: vi.fn(),
  onCollectionFilterSelected: vi.fn(),
  onUnreadChanged: vi.fn(async () => () => {}),
  onBookmarkChanged: vi.fn(async () => () => {}),
  onAnnotationChanged: vi.fn(async () => () => {}),
  onAnnotationReplaced: vi.fn(async () => () => {}),
  onAnnotationDeleted: vi.fn(async () => () => {}),
  onEntryTagsChanged: vi.fn(async () => () => {}),
  onAnnotationTagsChanged: vi.fn(async () => () => {}),
  onTagsChanged: vi.fn(async () => () => {}),
  pushError: vi.fn(),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => mocks }));
vi.mock("../providers/IndexStatusContext", () => ({
  useIndexStatus: () => ({ state: mocks.index }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let chooseInMenu: (value: CollectionFilter) => void;
let stop: ReturnType<typeof vi.fn>;
let current: ReturnType<typeof useCollectionFilter>;
function Capture() {
  const value = useCollectionFilter();
  useEffect(() => {
    current = value;
  }, [value]);
  return null;
}
const render = () =>
  act(async () =>
    root.render(
      <CollectionFilterProvider>
        <Capture />
      </CollectionFilterProvider>
    )
  );
beforeEach(() => {
  vi.clearAllMocks();
  mocks.index = "ready";
  stop = vi.fn();
  mocks.setCollectionFilterMenu.mockResolvedValue(undefined);
  mocks.onCollectionFilterSelected.mockImplementation(async (callback) => {
    chooseInMenu = callback;
    return stop;
  });
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("starts at All and keeps the View menu and the UI on the same option", async () => {
  await render();
  expect(current).toMatchObject({ filter: "all", countKind: null });
  expect(mocks.setCollectionFilterMenu).toHaveBeenLastCalledWith("all");

  await act(async () => current.setFilter("saved"));
  expect(current).toMatchObject({ filter: "saved", countKind: "saved" });
  expect(mocks.setCollectionFilterMenu).toHaveBeenLastCalledWith("saved");

  await act(async () => chooseInMenu("unread"));
  expect(current).toMatchObject({ filter: "unread", countKind: "unread" });
  expect(mocks.setCollectionFilterMenu).toHaveBeenLastCalledWith("unread");

  await act(async () => root.render(null));
  expect(stop).toHaveBeenCalledOnce();
});

it.each(["off", "preparing", "not_built", "failed"])(
  "filters without a count while the index is %s",
  async (index) => {
    mocks.index = index;
    await render();
    await act(async () => current.setFilter("unread"));
    expect(current).toMatchObject({ filter: "unread", countKind: null });
  }
);

it("reports a menu update that fails and keeps the choice", async () => {
  await render();
  const error = new Error("menu unavailable");
  mocks.setCollectionFilterMenu.mockRejectedValue(error);
  await act(async () => current.setFilter("saved"));
  expect(current.filter).toBe("saved");
  expect(mocks.pushError).toHaveBeenCalledWith(error);
});
