import { act, useContext, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Site } from "../types";
import SitesContext from "./SitesContext";
import { SitesProvider } from "./SitesProvider";

const favoriteState = vi.hoisted(() => ({
  favorites: [] as import("../favorites").FavoriteTarget[],
}));
vi.mock("./FavoritesContext", () => ({ useFavorites: () => favoriteState }));

const platform = vi.hoisted(() => ({
  listSites: vi.fn(),
  onEmbeddingsChanged: vi.fn(),
  onUnreadChanged: vi.fn(),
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

let sites: Site[] = [];
let favoriteSites: Site[] = [];
let refreshSites: () => Promise<void>;
function Capture() {
  const value = useContext(SitesContext);
  useEffect(() => {
    sites = value?.sites ?? [];
    favoriteSites = value?.favoriteSites ?? [];
    refreshSites = value!.refreshSites;
  }, [value]);
  return null;
}

let root: ReturnType<typeof createRoot>;
beforeEach(async () => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  sites = [];
  platform.listSites.mockResolvedValue([
    {
      id: "example.com",
      title: "example.com",
      __kind: "site" as const,
      entryCount: 1,
      unreadCount: 1,
    },
  ]);
  platform.onEmbeddingsChanged.mockResolvedValue(() => {});
  platform.onUnreadChanged.mockResolvedValue(() => {});
  root = createRoot(document.createElement("div"));
  await act(async () => {
    root.render(
      <SitesProvider>
        <Capture />
      </SitesProvider>
    );
  });
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("loads one-entry Sites and refreshes after live changes", async () => {
  expect(sites).toHaveLength(1);
  const embeddingsChanged = platform.onEmbeddingsChanged.mock.calls[0][0];
  const unreadChanged = platform.onUnreadChanged.mock.calls[0][0];

  await act(async () => {
    embeddingsChanged();
    unreadChanged({});
    await vi.advanceTimersByTimeAsync(400);
  });

  expect(platform.listSites).toHaveBeenCalledTimes(2);
});

it.each([
  "onBookmarkChanged",
  "onAnnotationChanged",
  "onAnnotationReplaced",
  "onAnnotationRemoved",
  "onEntryTagsChanged",
  "onAnnotationTagsChanged",
  "onTagsChanged",
] as const)("refreshes the Saved counts after %s", async (event) => {
  const changed = platform[event].mock.calls[0][0];

  await act(async () => {
    changed({});
    await vi.advanceTimersByTimeAsync(400);
  });

  expect(platform.listSites).toHaveBeenCalledTimes(2);
});

it("retains empty favorited Sites, updates counts, and removes only the favorite projection", async () => {
  favoriteState.favorites = [
    { type: "site", hostname: "example.com" },
    { type: "site", hostname: "empty.example" },
  ];
  await act(async () =>
    root.render(
      <SitesProvider>
        <Capture />
      </SitesProvider>
    )
  );
  expect(
    favoriteSites.map((site) => [site.id, site.entryCount, site.unreadCount])
  ).toEqual([
    ["example.com", 1, 1],
    ["empty.example", 0, 0],
  ]);
  platform.listSites.mockResolvedValue([]);
  await act(async () => refreshSites());
  expect(
    favoriteSites.every(
      (site) => site.entryCount === 0 && site.unreadCount === 0
    )
  ).toBe(true);
  expect(favoriteState.favorites).toHaveLength(2);
  favoriteState.favorites = [];
  await act(async () =>
    root.render(
      <SitesProvider>
        <Capture />
      </SitesProvider>
    )
  );
  expect(favoriteSites).toEqual([]);
});
