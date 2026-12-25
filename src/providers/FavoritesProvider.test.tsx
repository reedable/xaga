import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, afterEach, expect, it, vi } from "vitest";
import FavoritesProvider from "./FavoritesProvider";
import { useFavorites } from "./FavoritesContext";
import type { FavoriteChange, FavoriteTarget } from "../favorites";

const mocks = vi.hoisted(() => ({
  listFavorites: vi.fn(),
  setFavorite: vi.fn(),
  onFavoriteChanged: vi.fn(),
  onTagsChanged: vi.fn(),
  pushError: vi.fn(),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let current: ReturnType<typeof useFavorites>;
let changed: (change: FavoriteChange) => void;
let tagsChanged: () => void;
let root: ReturnType<typeof createRoot>;
function Probe() {
  const value = useFavorites();
  useEffect(() => {
    current = value;
  });
  return null;
}
const target: FavoriteTarget = { type: "entry", id: "missing" };
beforeEach(() => {
  vi.clearAllMocks();
  mocks.listFavorites.mockResolvedValue([target]);
  mocks.setFavorite.mockResolvedValue(undefined);
  mocks.onFavoriteChanged.mockImplementation(async (callback) => {
    changed = callback;
    return () => {};
  });
  mocks.onTagsChanged.mockImplementation(async (callback) => {
    tagsChanged = callback;
    return () => {};
  });
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});
const render = () =>
  act(async () =>
    root.render(
      <FavoritesProvider>
        <Probe />
      </FavoritesProvider>
    )
  );
it("retains unresolved targets and refuses to optimistically display failed writes", async () => {
  await render();
  expect(current.favorites).toEqual([target]);
  const error = new Error("read-only");
  mocks.setFavorite.mockRejectedValueOnce(error);
  await act(async () => {
    await expect(current.setFavorite(target, false)).rejects.toBe(error);
  });
  expect(current.favorites).toEqual([target]);
});
it("rereads the authority for delayed events and ignores stale snapshots", async () => {
  let initial!: (targets: FavoriteTarget[]) => void;
  mocks.listFavorites.mockImplementationOnce(
    () =>
      new Promise<FavoriteTarget[]>((resolve) => {
        initial = resolve;
      })
  );
  await render();
  mocks.listFavorites.mockResolvedValue([]);
  await act(async () => changed({ target, favorited: false }));
  await act(async () => initial([target]));
  expect(current.favorites).toEqual([]);
  // An older notification cannot re-favorite something already removed in storage.
  await act(async () => changed({ target, favorited: true }));
  expect(current.favorites).toEqual([]);
});

it("reports a projection error separately from a committed favorite write", async () => {
  await render();
  const error = new Error("projection unavailable");
  mocks.listFavorites.mockRejectedValueOnce(error);
  await act(async () => {
    await expect(
      current.setFavorite(target, true, { parent: "work", moveExisting: true })
    ).resolves.toBeUndefined();
  });
  expect(mocks.setFavorite).toHaveBeenCalledOnce();
  expect(mocks.pushError).toHaveBeenCalledWith(error);
});

it("rereads favorites when a tag merge replaces the favorites of merged tags", async () => {
  const merged: FavoriteTarget = { type: "tag", id: "survivor" };
  mocks.listFavorites.mockResolvedValueOnce([{ type: "tag", id: "loser" }]);
  await render();
  expect(current.favorites).toEqual([{ type: "tag", id: "loser" }]);
  mocks.listFavorites.mockResolvedValue([merged]);
  await act(async () => tagsChanged());
  expect(current.favorites).toEqual([merged]);
});
