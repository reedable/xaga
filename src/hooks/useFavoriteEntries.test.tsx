import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Entry } from "../types";
import { useFavoriteEntries } from "./useFavoriteEntries";

const mocks = vi.hoisted(() => {
  const callbacks: Record<string, (entry?: unknown) => void> = {};
  const register = (name: string) =>
    vi.fn(async (callback: (entry?: unknown) => void) => {
      callbacks[name] = callback;
      return () => {
        delete callbacks[name];
      };
    });
  return {
    callbacks,
    sink: { pushError: vi.fn() },
    platform: {
      listFavoriteEntries: vi.fn(),
      onFavoriteChanged: register("favorite"),
      onFaviconChanged: register("favicon"),
      onUnreadChanged: register("unread"),
      onBookmarkChanged: register("bookmark"),
      onEmbeddingsChanged: register("cache"),
    },
  };
});
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let entries: Entry[];
function Probe() {
  const current = useFavoriteEntries();
  useEffect(() => {
    entries = current;
  }, [current]);
  return null;
}
let root: ReturnType<typeof createRoot>;
const article: Entry = {
  __kind: "entry",
  color: null,
  id: "article",
  title: "Article",
  createdAt: "2026-10-29",
  url: "https://example.org",
  isFavorite: true,
  isUnread: true,
};
beforeEach(() => {
  vi.clearAllMocks();
  mocks.platform.listFavoriteEntries.mockResolvedValue([article]);
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("reads committed membership from files independently of cache events", async () => {
  await act(async () => root.render(<Probe />));
  expect(entries).toEqual([article]);
  mocks.platform.listFavoriteEntries.mockResolvedValue([]);
  await act(async () =>
    mocks.callbacks.unread({
      target: { type: "entry", id: article.id },
      favorited: false,
    })
  );
  expect(entries).toEqual([]);
  await act(async () => mocks.callbacks.cache());
  expect(entries).toEqual([]);
  mocks.platform.listFavoriteEntries.mockResolvedValue([
    { ...article, isUnread: false },
  ]);
  await act(async () =>
    mocks.callbacks.unread({
      target: { type: "entry", id: article.id },
      favorited: true,
    })
  );
  expect(entries).toEqual([{ ...article, isUnread: false }]);
});
it("does not allow an earlier cache request to overwrite a later refresh", async () => {
  let resolveInitial!: (entries: Entry[]) => void;
  mocks.platform.listFavoriteEntries.mockImplementationOnce(
    () =>
      new Promise<Entry[]>((resolve) => {
        resolveInitial = resolve;
      })
  );
  await act(async () => root.render(<Probe />));
  mocks.platform.listFavoriteEntries.mockResolvedValue([]);
  await act(async () => mocks.callbacks.cache());
  await act(async () => resolveInitial([article]));
  expect(entries).toEqual([]);
});

it("allows refreshed article metadata to replace the favorite command's snapshot", async () => {
  await act(async () => root.render(<Probe />));
  await act(async () => mocks.callbacks.unread(article));
  mocks.platform.listFavoriteEntries.mockResolvedValue([
    { ...article, title: "Updated title" },
  ]);
  await act(async () => mocks.callbacks.cache());
  expect(entries[0].title).toBe("Updated title");
  expect(entries[0].isFavorite).toBe(true);
});

vi.mock("../providers/FavoritesContext", () => {
  const favorites = [{ type: "entry", id: "article" }];
  return { useFavorites: () => ({ favorites }) };
});

it("refreshes favorited article colors for color-to-color and removal events", async () => {
  await act(async () => root.render(<Probe />));
  for (const color of ["blue", "green", undefined]) {
    mocks.platform.listFavoriteEntries.mockResolvedValue([
      { ...article, color },
    ]);
    await act(async () => mocks.callbacks.bookmark({ ...article, color }));
    expect(entries[0].color).toBe(color);
    expect(entries[0].isFavorite).toBe(true);
  }
});
