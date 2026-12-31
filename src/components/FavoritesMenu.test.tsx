import { CollectionFilterProvider } from "../providers/CollectionFilterProvider";
import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "../test/NavigationRouter";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import FavoritesMenu from "./FavoritesMenu";
import useRouter from "../hooks/useRouter";
import { useCollectionFilter } from "../hooks/useCollectionFilter";
import type { CollectionFilter } from "../collectionFilter";
import { FavoritesContext } from "../providers/FavoritesContext";
import FeedsContext from "../providers/FeedsContext";
import { FolderCountsContext } from "../providers/FolderCountsContext";
import TopicsContext from "../providers/TopicsContext";
import SitesContext from "../providers/SitesContext";
import { emptySite } from "../sites";
import type { Entry, Feed, Topic } from "../types";
import type {
  FavoriteTarget,
  FavoriteNode,
  FavoriteMenuItem,
} from "../favorites";
import { ALL_ENTITIES } from "../collections";

const mocks = vi.hoisted(() => ({
  entries: [] as Entry[],
  platform: {
    setCollectionFilterMenu: vi.fn().mockResolvedValue(undefined),
    onCollectionFilterSelected: vi.fn().mockResolvedValue(() => {}),
    onUnreadChanged: vi.fn(async (_changed: () => void) => () => {}),
    onBookmarkChanged: vi.fn(async () => () => {}),
    onAnnotationChanged: vi.fn(async () => () => {}),
    onAnnotationReplaced: vi.fn(async () => () => {}),
    onAnnotationDeleted: vi.fn(async () => () => {}),
    onEntryTagsChanged: vi.fn(async () => () => {}),
    onAnnotationTagsChanged: vi.fn(async () => () => {}),
    onTagsChanged: vi.fn(async () => () => {}),
    setFavoritesMenu: vi.fn(),
    onFavoriteMenuSelected: vi.fn(),
    readTopic: vi.fn(),
    listTopics: vi.fn(),
  },
  sink: { pushError: vi.fn() },
  readOnly: false,
  setFavorite: vi.fn(),
  storage: { getViewState: vi.fn(), setViewState: vi.fn() },
}));
vi.mock("../providers/IndexStatusContext", () => ({
  useIndexStatus: () => ({ state: "ready" }),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("../hooks/useFavoriteEntries", () => ({
  useFavoriteEntries: () => mocks.entries,
}));
vi.mock("../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../storage/viewState", () => mocks.storage);
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
const feed: Feed = {
  __kind: "feed",
  articleView: null,
  id: "feed",
  title: "Zulu Feed",
  createdAt: "now",
  members: [],
  url: "https://example.com/feed",
  isFavorite: true,
  entryCount: 10,
  unreadCount: 5,
  savedCount: 0,
};
const topic: Topic = {
  ...feed,
  __kind: "topic",
  threshold: null,
  id: "topic",
  title: "Alpha Topic",
  unreadCount: 2,
  savedCount: 0,
};
const article: Entry = {
  __kind: "entry",
  color: null,
  id: "article",
  title: "Article",
  createdAt: "now",
  url: "https://example.com/article",
  isFavorite: true,
};
let root: ReturnType<typeof createRoot>;
let router: ReturnType<typeof useRouter>;
let chooseFilter: (filter: CollectionFilter) => void;
let selected: (key: string) => void;
let unlisten: ReturnType<typeof vi.fn>;
let favorites: FavoriteTarget[];
let tree: FavoriteNode[] | undefined;
let feeds: Feed[];
let topics: Topic[];
let loaded: boolean;
const folderCounts = new Map([
  ["research", { entryCount: 10, unreadCount: 6, savedCount: 0 }],
  ["articles", { entryCount: 1, unreadCount: 0, savedCount: 0 }],
  ["empty", { entryCount: 0, unreadCount: 0, savedCount: 0 }],
]);
function Host() {
  const value = useRouter();
  const { setFilter } = useCollectionFilter();
  useEffect(() => {
    router = value;
    chooseFilter = setFilter;
  }, [value, setFilter]);
  return <FavoritesMenu />;
}
async function render() {
  await act(async () =>
    root.render(
      <MemoryRouter initialEntries={[{ pathname: "/", state: {} }]}>
        <CollectionFilterProvider>
          <FavoritesContext.Provider
            value={{
              favorites,
              tree: tree ?? favorites,
              organizeFavorites: vi.fn(),
              setFavorite: mocks.setFavorite,
            }}
          >
            <FeedsContext.Provider
              value={{
                feeds,
                hasLoaded: loaded,
                favoriteFeedIds: feeds.map((f) => f.id),
                error: null,
                loading: false,
                loadingFeedIds: new Set(),
                refreshing: false,
                refreshingRef: { current: false },
                refreshAbortRef: { current: new AbortController() },
                setError: vi.fn(),
                setLoading: vi.fn(),
                setLoadingSet: vi.fn(),
                setRefreshing: vi.fn(),
                setFeeds: vi.fn(),
              }}
            >
              <TopicsContext.Provider
                value={{
                  topics,
                  hasLoaded: loaded,
                  favoriteTopicIds: topics.map((t) => t.id),
                  setTopics: vi.fn(),
                }}
              >
                <SitesContext.Provider
                  value={{
                    sites: [],
                    favoriteSites: favorites.some((p) => p.type === "site")
                      ? [emptySite("example.com")]
                      : [],
                    hasLoaded: loaded,
                    refreshSites: vi.fn(),
                  }}
                >
                  <FolderCountsContext.Provider value={folderCounts}>
                    <Host />
                  </FolderCountsContext.Provider>
                </SitesContext.Provider>
              </TopicsContext.Provider>
            </FeedsContext.Provider>
          </FavoritesContext.Provider>
        </CollectionFilterProvider>
      </MemoryRouter>
    )
  );
}
function items(): FavoriteMenuItem[] {
  return mocks.platform.setFavoritesMenu.mock.calls.at(-1)![0];
}
async function click(title: string) {
  await act(async () =>
    selected(items().find((item) => item.title === title)!.key)
  );
}
function button(text: string) {
  return [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (b) => b.getAttribute("data-testid") === text
  )!;
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.platform.setFavoritesMenu.mockResolvedValue(undefined);
  unlisten = vi.fn();
  mocks.platform.onFavoriteMenuSelected.mockImplementation(async (callback) => {
    selected = callback;
    return unlisten;
  });
  mocks.storage.getViewState.mockResolvedValue(undefined);
  mocks.storage.setViewState.mockResolvedValue(undefined);
  mocks.setFavorite.mockResolvedValue(undefined);
  mocks.entries = [article];
  mocks.readOnly = false;
  tree = undefined;
  favorites = [
    { type: "entry", id: "article" },
    { type: "feed", id: "feed" },
    { type: "topic", id: "topic" },
    { type: "site", hostname: "example.com" },
  ];
  feeds = [feed];
  topics = [topic];
  loaded = true;
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});

it("shares the sidebar order and updates titles, counts and membership", async () => {
  await render();
  await act(async () => chooseFilter("unread"));
  expect(items().map((i) => i.title)).toEqual([
    "Zulu Feed",
    "Alpha Topic",
    "Article",
    "example.com",
  ]);
  await act(async () => chooseFilter("all"));
  expect(items().map((i) => i.title)).toEqual([
    "Alpha Topic",
    "Article",
    "example.com",
    "Zulu Feed",
  ]);
  await act(async () => chooseFilter("unread"));
  expect(items().map((i) => i.title)).toEqual([
    "Zulu Feed",
    "Alpha Topic",
    "Article",
    "example.com",
  ]);
  // A count that changes under the same filter moves nothing.
  const [changed] = mocks.platform.onUnreadChanged.mock.calls.at(-1)!;
  changed();
  topics = [
    { ...topic, unreadCount: 20, savedCount: 0, title: "Renamed Topic" },
  ];
  await render();
  expect(items().map((i) => i.title)).toEqual([
    "Zulu Feed",
    "Renamed Topic",
    "Article",
    "example.com",
  ]);
  feeds = [];
  favorites = favorites.filter((p) => p.type !== "feed");
  await render();
  expect(items().some((i) => i.title === feed.title)).toBe(false);
  expect(mocks.setFavorite).not.toHaveBeenCalled();
});

it("routes every target through sidebar navigation, including article scope and empty Sites", async () => {
  await render();
  await click("Zulu Feed");
  expect(router.state).toEqual({ collectionId: "feed", isFavorite: true });
  await click("Alpha Topic");
  expect(router.state).toEqual({ collectionId: "topic", isFavorite: true });
  await click("example.com");
  expect(router.state).toEqual({
    collectionId: "example.com",
    isFavorite: true,
  });
  await click("Article");
  expect(router.state).toEqual({
    isFavorite: true,
    entryId: "article",
    url: article.url,
    openingOrigin: "ordinary",
    openingRevision: expect.any(Number),
  });
  await act(async () => selected("all"));
  expect(router.state.collectionId).toBe(ALL_ENTITIES.id);
});

it("keeps All Items navigation with no favorites and ignores delayed clicks after removal", async () => {
  await render();
  const stale = items()[0].key;
  feeds = [];
  topics = [];
  mocks.entries = [];
  favorites = [];
  await render();
  expect(items()).toEqual([]);
  const previous = router.state;
  await act(async () => selected(stale));
  expect(router.state).toBe(previous);
  await act(async () => selected("all"));
  expect(router.state.collectionId).toBe(ALL_ENTITIES.id);
});

it("projects loading separately and opens unavailable-target actions without a sidebar in read-only mode", async () => {
  mocks.readOnly = true;
  favorites = [{ type: "topic", id: "missing" }];
  feeds = [];
  topics = [];
  mocks.entries = [];
  loaded = false;
  await render();
  expect(items()).toEqual([expect.objectContaining({ enabled: false })]);
  loaded = true;
  await render();
  await act(async () => selected(items().find((item) => item.enabled)!.key));
  expect(
    document.querySelector('[role="dialog"][aria-describedby]')
  ).not.toBeNull();
  expect(button("remove-favorite").disabled).toBe(true);
  mocks.platform.readTopic.mockRejectedValue({
    code: "topic:not-found",
    message: "missing",
  });
  await act(async () => button("retry").click());
  expect(mocks.platform.readTopic).toHaveBeenCalled();
  expect(document.querySelector('[role="status"]')?.textContent).toMatch(/\S/);
  await act(async () => button("close").click());
  await act(async () => selected("all"));
  expect(router.state.collectionId).toBe(ALL_ENTITIES.id);
  expect(mocks.setFavorite).not.toHaveBeenCalled();
});

it("removes only an unavailable favorite without changing navigation", async () => {
  favorites = [{ type: "topic", id: "missing" }];
  feeds = [];
  topics = [];
  mocks.entries = [];
  await render();
  await act(async () => selected(items().find((item) => item.enabled)!.key));
  const previous = router.state;
  await act(async () => button("remove-favorite").click());
  expect(mocks.setFavorite).toHaveBeenCalledWith(favorites[0], false);
  expect(router.state).toBe(previous);
});

it("serializes native updates and applies the latest snapshot after an in-flight update", async () => {
  let finish!: () => void;
  mocks.platform.setFavoritesMenu.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      })
  );
  await render();
  topics = [{ ...topic, title: "Latest" }];
  await render();
  expect(mocks.platform.setFavoritesMenu).toHaveBeenCalledTimes(1);
  await act(async () => finish());
  expect(items().some((i) => i.title === "Latest")).toBe(true);
  await act(async () => root.unmount());
  expect(unlisten).toHaveBeenCalledTimes(1);
  root = createRoot(document.createElement("div"));
});

it("projects nested sorted submenus, empty groups, and current descendant navigation", async () => {
  tree = [
    {
      type: "group",
      id: "research",
      title: "Research",
      children: [
        { type: "topic", id: "topic" },
        {
          type: "group",
          id: "articles",
          title: "Articles",
          children: [{ type: "entry", id: "article" }],
        },
        { type: "feed", id: "feed" },
      ],
    },
    { type: "group", id: "empty", title: "Empty group", children: [] },
    { type: "site", hostname: "example.com" },
  ];
  await render();
  await act(async () => chooseFilter("unread"));
  expect(items().map((item) => item.title)).toEqual([
    "example.com",
    "Research",
    "Empty group",
  ]);
  expect(items()[1].children?.map((item) => item.title)).toEqual([
    "Zulu Feed",
    "Alpha Topic",
    "Articles",
  ]);
  expect(items()[2].children).toEqual([]);
  const articleKey = items()[1].children?.[2].children?.[0].key;
  await act(async () => selected(articleKey!));
  expect(router.state).toMatchObject({
    entryId: "article",
    isFavorite: true,
  });
  await act(async () => chooseFilter("all"));
  expect(items().map((item) => item.title)).toEqual([
    "example.com",
    "Empty group",
    "Research",
  ]);
  expect(items()[2].children?.map((item) => item.title)).toEqual([
    "Alpha Topic",
    "Zulu Feed",
    "Articles",
  ]);
  const staleKey = items()[2].children?.[2].children?.[0].key;
  tree = [
    { type: "group", id: "empty", title: "Renamed empty group", children: [] },
  ];
  await render();
  await act(async () => selected(staleKey!));
  expect(items().map((item) => item.title)).toEqual(["Renamed empty group"]);
  expect(router.state).toMatchObject({
    entryId: "article",
    isFavorite: true,
  });
});
