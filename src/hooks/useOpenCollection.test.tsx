import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, vi } from "vitest";
import { ALL_ENTITIES, IMPORTED, TRASH } from "../collections";
import type { SmartFolder } from "../smartFolders";
import { emptySite } from "../sites";
import { CollectionProviders, type Lists } from "../test/CollectionProviders";
import { MemoryRouter } from "../test/NavigationRouter";
import type { Feed, NavigationState, Tag, Topic } from "../types";
import { useOpenCollection, type OpenCollection } from "./useOpenCollection";

const mocks = vi.hoisted(() => ({ indexing: "available" }));
vi.mock("./useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.indexing,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const feed: Feed = {
  __kind: "feed",
  articleView: null,
  id: "feed",
  title: "Feed",
  createdAt: "2026-01-01",
  url: "https://example.org/feed",
  members: [],
  isFavorite: true,
  entryCount: 0,
  unreadCount: 0,
  savedCount: 0,
};
const topic: Topic = {
  ...feed,
  __kind: "topic",
  threshold: null,
  id: "topic",
  title: "Topic",
};
const site = emptySite("example.org");
const tag: Tag = { __kind: "tag", id: "tag", title: "Tag" };
const folder = { id: "folder", name: "Folder" } as SmartFolder;
const lists: Lists = {
  feeds: [feed],
  topics: [topic],
  sites: [site],
  tags: [tag],
  folders: [folder],
  favorites: [{ type: "smart-folder", id: "folder" }],
  years: [2024],
};

async function find(
  state: NavigationState,
  overrides: Lists = {}
): Promise<OpenCollection> {
  let found!: OpenCollection;
  function Host() {
    const value = useOpenCollection();
    useEffect(() => {
      found = value;
    }, [value]);
    return null;
  }
  const root = createRoot(document.createElement("div"));
  await act(async () =>
    root.render(
      <MemoryRouter initialEntries={[{ pathname: "/", state }]}>
        <CollectionProviders lists={{ ...lists, ...overrides }}>
          <Host />
        </CollectionProviders>
      </MemoryRouter>
    )
  );
  await act(async () => root.unmount());
  return found;
}

beforeEach(() => {
  mocks.indexing = "available";
});

it.each([
  [ALL_ENTITIES.id, "All Items"],
  [IMPORTED.id, "Imported"],
  [TRASH.id, "Trash"],
  ["feed", "Feed"],
  ["topic", "Topic"],
  ["example.org", "example.org"],
  ["tag", "Tag"],
  ["history:lastSevenDays", "Last 7 Days"],
  ["history:2024", "2024"],
])("finds %s in its own place", async (collectionId, title) => {
  const found = await find({ collectionId });
  expect(found).toMatchObject({
    collection: { id: collectionId, title },
    listedId: collectionId,
    isMissing: false,
  });
  expect(found.favoriteId).toBeUndefined();
  expect(found.collection).not.toHaveProperty(
    "createdAt",
    new Date(0).toISOString()
  );
});

it("opens All Items for a route without a Collection", async () => {
  expect((await find({})).listedId).toBe(ALL_ENTITIES.id);
});

it.each([
  ["feed", { type: "feed", id: "feed" }],
  ["topic", { type: "topic", id: "topic" }],
  ["example.org", { type: "site", hostname: "example.org" }],
  ["tag", { type: "tag", id: "tag" }],
  ["history:today", { type: "history", id: "today" }],
] as const)(
  "finds %s in Favorites first, and in its own place once it leaves them",
  async (collectionId, favorite) => {
    const state = { collectionId, isFavorite: true };
    const inFavorites = await find(state, { favorites: [favorite] });
    expect(inFavorites.collection?.id).toBe(collectionId);
    expect(inFavorites.favoriteId).toBe(collectionId);
    expect(inFavorites.listedId).toBeUndefined();

    const removed = await find(state, { favorites: [] });
    expect(removed.collection?.id).toBe(collectionId);
    expect(removed.favoriteId).toBeUndefined();
    expect(removed.listedId).toBe(collectionId);

    // Opened from its own list, it is not highlighted in Favorites.
    const listed = await find({ collectionId }, { favorites: [favorite] });
    expect(listed.favoriteId).toBeUndefined();
    expect(listed.listedId).toBe(collectionId);
  }
);

it("finds a Smart Folder in Favorites, its only place", async () => {
  for (const isFavorite of [undefined, true])
    expect(await find({ collectionId: "folder", isFavorite })).toMatchObject({
      collection: { __kind: "smart-folder", title: "Folder" },
      favoriteId: "folder",
      isMissing: false,
    });
  expect(
    (await find({ collectionId: "folder" }, { folders: [] })).isMissing
  ).toBe(true);
});

it("finds a folder at any depth of Favorites, its only place", async () => {
  const favorites: Lists["favorites"] = [
    {
      type: "group",
      id: "outer",
      title: "Outer",
      children: [{ type: "group", id: "inner", title: "Inner", children: [] }],
    },
  ];
  expect(await find({ collectionId: "inner" }, { favorites })).toEqual({
    collection: { __kind: "folder", id: "inner", title: "Inner" },
    favoriteId: "inner",
    isMissing: false,
  });
  // It is missing only once Favorites has loaded without it.
  expect(
    (await find({ collectionId: "inner" }, { favorites: false })).isMissing
  ).toBe(false);
  expect(
    (await find({ collectionId: "inner" }, { favorites: [] })).isMissing
  ).toBe(true);
});

it("finds a favorite Site and year that no longer have articles, and a favorite Tag being merged", async () => {
  const empty: Lists = {
    favorites: [
      { type: "site", hostname: "example.org" },
      { type: "history", id: "2024" },
      { type: "tag", id: "old" },
    ],
    sites: [],
    favoriteSites: [site],
    years: [],
    merging: [
      {
        sourceId: "old",
        destinationId: "tag",
        survivorId: "tag",
        destinationName: "Tag",
      },
    ],
  };
  for (const [collectionId, title] of [
    ["example.org", "example.org"],
    ["history:2024", "2024"],
    ["old", "Tag"],
  ]) {
    expect(await find({ collectionId, isFavorite: true }, empty)).toMatchObject(
      {
        collection: { id: collectionId, title },
        favoriteId: collectionId,
      }
    );
    expect((await find({ collectionId }, empty)).isMissing).toBe(true);
  }
});

it.each([
  { feeds: false },
  { topics: false },
  { sites: false },
  { sitesFailed: true },
  { tags: false },
  { folders: false },
  { years: false },
] satisfies Lists[])(
  "waits for every list before it reports a missing Collection: %o",
  async (loading) => {
    expect((await find({ collectionId: "gone" })).isMissing).toBe(true);
    expect(await find({ collectionId: "gone" }, loading)).toEqual({
      isMissing: false,
    });
  }
);

it("highlights nothing until Favorites have loaded", async () => {
  const found = await find(
    { collectionId: "feed", isFavorite: true },
    { favorites: false }
  );
  expect(found.collection?.id).toBe("feed");
  expect(found.favoriteId).toBeUndefined();
  expect(found.listedId).toBeUndefined();
});

it("finds a favorite article only in Favorites", async () => {
  const state = { entryId: "article", isFavorite: true };
  expect(
    await find(state, { favorites: [{ type: "entry", id: "article" }] })
  ).toEqual({ isMissing: false, favoriteId: "article" });
  expect(await find(state)).toEqual({ isMissing: true });
  expect((await find(state, { favorites: false })).isMissing).toBe(false);
  // Without isFavorite the article is only open for reading.
  expect((await find({ entryId: "article" })).listedId).toBe(ALL_ENTITIES.id);
});

it("keeps only what the Sidebar lists without the index", async () => {
  mocks.indexing = "disabled";
  for (const collectionId of ["feed", "history:today", TRASH.id])
    expect((await find({ collectionId })).listedId).toBe(collectionId);
  for (const state of [
    { collectionId: "topic" },
    { collectionId: "example.org" },
    { collectionId: "tag" },
    { collectionId: "folder" },
    { tagIds: ["tag", "other"] },
    { entryId: "article", isFavorite: true },
  ])
    expect((await find(state)).isMissing).toBe(true);
});
