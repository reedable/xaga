const library = vi.hoisted(() => ({
  readOnly: false,
  folderIds: [] as string[],
}));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => library.readOnly,
}));
const appearance = vi.hoisted(() => ({
  showSidebar: true,
  setShowSidebar: vi.fn(),
}));
vi.mock("../../hooks/useAppearance", () => ({
  useAppearance: () => appearance,
}));
import type { CollectionFilter } from "../../collectionFilter";
import { EMPTY_CRITERIA } from "../../smartFolders";
import type { TagMerge } from "../../domain";
import type { ResolvedFavoriteNode } from "../../utils/projectFavoriteTree";
import {
  act,
  forwardRef,
  useEffect,
  useImperativeHandle,
  useState,
} from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "../../test/NavigationRouter";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import useRouter from "../../hooks/useRouter";
import type {
  Article,
  Feed,
  Topic,
  ListEntity,
  NavigationState,
  Site,
} from "../../types";
import { ALL_ENTITIES } from "../../collections";
import type { FavoriteTarget } from "../../favorites";
import { CollectionProviders } from "../../test/CollectionProviders";
import { emptySite } from "../../sites";
import { EntityList } from "./EntityList";

const mocks = vi.hoisted(() => {
  const callbacks: Record<string, (value: never) => void> = {};
  const register = (name: string) => (callback: (value: never) => void) => {
    callbacks[name] = callback;
    return () => {
      delete callbacks[name];
    };
  };
  return {
    callbacks,
    saveViewState: vi.fn(),
    events: Object.fromEntries(
      [
        "onFeedsRefreshed",
        "onUnreadChanged",
        "onBookmarkChanged",
        "onAnnotationChanged",
        "onAnnotationReplaced",
        "onAnnotationDeleted",
        "onEmbeddingsChanged",
      ].map((name) => [name, register(name)])
    ),
    scrollIntoView: vi.fn(({ done }: { done?: () => void }) => done?.()),
    tagEntries: vi.fn(),
    historyEntries: vi.fn(),
    embeddingState: "unavailable",
    indexState: "ready" as string,
    missing: "nothing",
    tagContext: {
      tags: [
        { id: "tag-a", title: "Research", __kind: "tag" as const },
        { id: "tag-b", title: "Work", __kind: "tag" as const },
      ],
      merging: [] as TagMerge[],
    },
    read: vi.fn(),
    sink: { pushError: vi.fn() },
    entries: {
      listEntries: vi.fn(),
      listAllEntities: vi.fn(),
      markEntriesRead: vi.fn(),
    },
    topics: { topics: [] as Topic[], listTopicEntities: vi.fn() },
    sites: {
      sites: [] as Site[],
      favoriteSites: [] as Site[],
      listSiteEntries: vi.fn(),
    },
    editSite: vi.fn(),
    editFeed: vi.fn(),
    editTopic: vi.fn(),
    feeds: { feeds: [] as Feed[], loading: false, refreshAllFeeds: vi.fn() },
    favorites: [] as Article[],
    favoriteCollections: [] as FavoriteTarget[],
    years: [] as number[],
    favoriteHierarchy: [] as ResolvedFavoriteNode[],
  };
});
vi.mock("../../providers/IndexStatusContext", () => ({
  useIndexStatus: () => ({
    state: mocks.indexState,
    missing: mocks.missing,
  }),
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.embeddingState,
}));
const libraryFilter = vi.hoisted(() => ({ tagIds: [], text: "" }));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({
    countKind: null,
    libraryFilter,
    libraryFiltering: false,
  }),
}));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
const platform = {
  getLibrary: async () => "/fixture/Xaga",
  readArticleScope: mocks.read,
  listTagEntities: mocks.tagEntries,
  listHistoryEntries: mocks.historyEntries,
  onReadingHistoryCleared: async () => () => {},
  evaluateSmartFolder: vi.fn(),
};
vi.mock("../../storage/viewState", () => ({
  setViewState: mocks.saveViewState,
}));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../../hooks/useEntries", () => ({ default: () => mocks.entries }));
vi.mock("../../hooks/useTopics", () => ({ useTopics: () => mocks.topics }));
vi.mock("../../hooks/useSites", () => ({ useSites: () => mocks.sites }));
vi.mock("../../hooks/useFeeds", () => ({ useFeeds: () => mocks.feeds }));
vi.mock("../../hooks/useFavoriteEntries", () => ({
  useFavoriteEntries: () => mocks.favorites,
}));
vi.mock("../../hooks/useResolvedFavorites", () => ({
  useResolvedFavorites: () => ({
    hierarchy: mocks.favoriteHierarchy,
    targets: mocks.favorites,
  }),
}));
vi.mock("../../hooks/useEvents", () => ({ useEvents: () => mocks.events }));
vi.mock("../EntityStatus", () => ({
  default: ({ entity }: { entity: { id: string; isUnread?: boolean } }) => (
    <span data-status-id={entity.id} data-unread={entity.isUnread} />
  ),
}));
vi.mock("react-virtuoso", () => ({
  GroupedVirtuoso: forwardRef(function GroupedRows(
    {
      groupCounts,
      groupContent,
      itemContent,
      rangeChanged,
    }: {
      groupCounts: number[];
      groupContent: (index: number) => React.ReactNode;
      rangeChanged: (range: { startIndex: number; endIndex: number }) => void;
      itemContent: (index: number, group: number) => React.ReactNode;
    },
    ref
  ) {
    useImperativeHandle(ref, () => ({
      scrollIntoView: mocks.scrollIntoView,
    }));
    useEffect(() => {
      rangeChanged({ startIndex: 0, endIndex: 1 });
    }, [rangeChanged]);
    const starts = groupCounts.map((_, group) =>
      groupCounts.slice(0, group).reduce((sum, count) => sum + count, 0)
    );
    return (
      <div>
        {groupCounts.map((count, group) => {
          const first = starts[group];
          return (
            <section key={group}>
              {groupContent(group)}
              {Array.from({ length: count }, (_, index) => (
                <div key={first + index}>
                  {itemContent(first + index, group)}
                </div>
              ))}
            </section>
          );
        })}
      </div>
    );
  }),
  Virtuoso: forwardRef(function Rows(
    {
      data,
      itemContent,
      rangeChanged,
    }: {
      data: ListEntity[];
      rangeChanged: (range: { startIndex: number; endIndex: number }) => void;
      itemContent: (index: number, entity: ListEntity) => React.ReactNode;
    },
    ref
  ) {
    useImperativeHandle(ref, () => ({
      scrollIntoView: mocks.scrollIntoView,
    }));
    useEffect(() => {
      rangeChanged({ startIndex: 0, endIndex: Math.min(data.length - 1, 1) });
    }, [data, rangeChanged]);
    return (
      <div>
        {data.map((entity, index) => (
          <div key={entity.id}>{itemContent(index, entity)}</div>
        ))}
      </div>
    );
  }),
}));
vi.mock("../EditTagDialogs", () => ({
  EditTagDialogs: ({
    tag,
    open,
    onClose,
  }: {
    tag: { title: string };
    open: boolean;
    onClose: () => void;
  }) =>
    open ? (
      <div role="dialog" aria-label={`Edit ${tag.title}`}>
        <button data-testid="close-tag-dialog" onClick={onClose} />
      </div>
    ) : null,
}));
vi.mock("../TagActions", () => ({ TagActions: () => null }));
vi.mock("../dialogs/EditFavoriteDialog", () => ({ default: () => null }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let route: ReturnType<typeof useRouter>;
function Observe() {
  const current = useRouter();
  useEffect(() => {
    route = current;
  }, [current]);
  return null;
}
// Reads the lists again when the route changes.
function Lists({ children }: { children: React.ReactNode }) {
  useRouter();
  return (
    <CollectionProviders
      lists={{
        feeds: mocks.feeds.feeds,
        topics: mocks.topics.topics,
        sites: mocks.sites.sites,
        favoriteSites: mocks.sites.favoriteSites,
        tags: mocks.tagContext.tags,
        merging: mocks.tagContext.merging,
        folders: library.folderIds.map((id) => ({
          id,
          name: "Fixture folder",
          criteria: EMPTY_CRITERIA,
        })),
        favorites: [
          ...mocks.favorites.map(({ id }) => ({ type: "entry" as const, id })),
          ...mocks.favoriteCollections,
        ],
        years: mocks.years,
      }}
    >
      {children}
    </CollectionProviders>
  );
}
let chooseFilter: (filter: CollectionFilter) => void;
let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
let article: Article;
const rows = () => [
  ...container.querySelectorAll<HTMLElement>(".MuiListItemButton-root"),
];
function ListHost({
  initialFilter,
  selectable,
}: {
  initialFilter: CollectionFilter;
  selectable: boolean;
}) {
  const [filter, setFilter] = useState<CollectionFilter>(initialFilter);
  useEffect(() => {
    chooseFilter = setFilter;
  }, []);
  return (
    <EntityList
      filter={filter}
      isSelectableHeader={selectable}
      addActions={{ feeds: [], topics: [], favorites: [] }}
      onEditFeed={mocks.editFeed}
      onEditTopic={mocks.editTopic}
      onEditSite={mocks.editSite}
    />
  );
}

async function render(
  state: NavigationState & { filter?: CollectionFilter } = {
    isFavorite: true,
    entryId: "article",
  },
  selectable = false
) {
  const { filter: initialFilter = "unread", ...navigationState } = state;
  await act(async () => {
    root.render(
      <MemoryRouter
        initialEntries={[{ pathname: "/", state: navigationState }]}
      >
        <Observe />
        <Lists>
          <ListHost initialFilter={initialFilter} selectable={selectable} />
        </Lists>
      </MemoryRouter>
    );
  });
}
async function selectFilter(filter: CollectionFilter) {
  await act(async () => chooseFilter(filter));
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.embeddingState = "unavailable";
  mocks.indexState = "ready";
  mocks.missing = "nothing";
  article = {
    __kind: "entry",
    id: "article",
    title: "Pinned article",
    color: null,
    comment: null,
    favicon: null,
    url: "https://example.org/a",
    createdAt: "2026-10-29",

    isUnread: true,
    isFavorite: true,
    content: "First passage. Last passage.",
    annotations: [
      {
        __kind: "annotation",
        id: "late",
        title: "Last",
        text: ["Last"],
        occurrence: [0],
        reference: "article",
        color: "yellow",
        createdAt: "2026-10-29",
        comment: null,
      },
      {
        __kind: "annotation",
        id: "early",
        title: "First",
        text: ["First"],
        occurrence: [0],
        reference: "article",
        color: "yellow",
        createdAt: "2026-10-29",
        comment: null,
      },
    ],
  };
  mocks.tagContext.tags = [
    { id: "tag-a", title: "Research", __kind: "tag" as const },
    { id: "tag-b", title: "Work", __kind: "tag" as const },
  ];
  mocks.tagContext.merging = [];
  mocks.tagEntries.mockResolvedValue([article]);
  mocks.favorites = [article];
  mocks.favoriteCollections = [];
  mocks.favoriteHierarchy = [];
  mocks.feeds.feeds = [];
  mocks.topics.topics = [];
  mocks.sites.sites = [];
  mocks.sites.favoriteSites = [];
  mocks.entries.listAllEntities.mockResolvedValue([]);
  mocks.read.mockImplementation(async () => structuredClone(article));
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it("keeps the article scope while selecting annotations and moving with the keyboard", async () => {
  await render();
  expect(rows().map((row) => row.textContent)).toEqual([
    "Pinned article",
    "First",
    "Last",
  ]);
  expect(container.querySelector('[data-testid="mark-all-read"]')).toBeNull();
  await act(async () => rows()[1].click());
  expect(route.state).toMatchObject({
    isFavorite: true,
    entryId: "article",
    annotationId: "early",
  });
  expect(rows()[1].classList.contains("Mui-selected")).toBe(true);
  expect(rows()[0].classList.contains("Mui-selected")).toBe(false);
  await act(async () =>
    rows()[1].dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })
    )
  );
  expect(route.state.annotationId).toBe("late");
  expect(document.activeElement).toBe(rows()[2]);
  expect(mocks.read).toHaveBeenCalledTimes(1);
});

it("preserves the open list and hidden-sidebar header after unpinning or marking read", async () => {
  await render(undefined, true);
  mocks.favorites = [];
  await render(undefined, true);
  await act(async () =>
    mocks.callbacks.onUnreadChanged([
      {
        ...article,
        isUnread: false,
        isFavorite: false,
      },
    ] as never)
  );
  expect(rows()).toHaveLength(3);
  expect(route.state).toMatchObject({ entryId: "article", isFavorite: true });
  expect(container.querySelector('[role="combobox"]')?.textContent).toBe(
    "Pinned article"
  );
  expect(mocks.read).toHaveBeenCalledTimes(1);
});

it("keeps an open History list unchanged when the index and unread states change", async () => {
  const visitedAt = new Date().toISOString();
  const visited = (entry: Article) => ({ entry, visitedAt });
  const other = { ...article, id: "other", title: "Marked unread later" };
  mocks.historyEntries.mockResolvedValue([visited(article)]);
  await render({ collectionId: "history:today" });
  expect(rows().map((row) => row.textContent)).toEqual(["Pinned article"]);

  // Reading the list again would now drop one article and add the other.
  mocks.historyEntries.mockResolvedValue([visited(other)]);
  await act(async () => {
    mocks.callbacks.onUnreadChanged([
      { ...article, isUnread: false },
      other,
    ] as never);
    mocks.callbacks.onEmbeddingsChanged(undefined as never);
  });
  expect(rows().map((row) => row.textContent)).toEqual(["Pinned article"]);
  expect(mocks.historyEntries).toHaveBeenCalledOnce();
});

it("reflects annotation additions, reordered edits, replacements and removals from the authoritative article", async () => {
  await render();
  article.annotations.push({
    ...article.annotations[0],
    id: "new",
    title: "passage",
    text: ["passage"],
    occurrence: [0],
  });
  await act(async () =>
    mocks.callbacks.onAnnotationChanged({
      ...article.annotations[2],
      url: article.url,
    } as never)
  );
  expect(rows().map((row) => row.textContent)).toEqual([
    "Pinned article",
    "First",
    "passage",
    "Last",
  ]);
  article.annotations[1] = {
    ...article.annotations[1],
    title: "Last passage",
    text: ["Last passage"],
  };
  await act(async () =>
    mocks.callbacks.onAnnotationChanged({
      ...article.annotations[1],
      url: article.url,
    } as never)
  );
  expect(rows()[1].textContent).toBe("passage");
  await act(async () => rows()[3].click());
  const oldId = article.annotations[1].id;
  article.annotations[1] = { ...article.annotations[1], id: "replacement" };
  await act(async () =>
    mocks.callbacks.onAnnotationReplaced({
      oldId,
      entity: { ...article.annotations[1], url: article.url },
    } as never)
  );
  expect(route.state.annotationId).toBe("replacement");
  article.annotations = article.annotations.filter(
    (annotation) => annotation.id !== "replacement"
  );
  await act(async () =>
    mocks.callbacks.onAnnotationDeleted("replacement" as never)
  );
  expect(rows()).toHaveLength(3);
});

it("keeps a reading-state event that arrives while an older article snapshot is loading", async () => {
  let resolve!: (value: Article) => void;
  const snapshot = structuredClone(article);
  mocks.read.mockImplementationOnce(
    () =>
      new Promise<Article>((done) => {
        resolve = done;
      })
  );
  await render();
  await act(async () =>
    mocks.callbacks.onUnreadChanged([{ ...article, isUnread: false }] as never)
  );
  await act(async () => resolve(snapshot));
  expect(rows()).toHaveLength(3);
  expect(
    container
      .querySelector('[data-status-id="article"]')
      ?.getAttribute("data-unread")
  ).toBe("false");
  expect(route.state).toMatchObject({ entryId: "article", isFavorite: true });
  expect(mocks.read).toHaveBeenCalledTimes(1);
});

function expectNoListFilter() {
  expect(container.querySelector('[data-testid="filter-items"]')).toBeNull();
  expect(container.querySelector('[name="list-filter"]')).toBeNull();
  expect(container.querySelector('[aria-label="Filter items"]')).toBeNull();
  expect(container.textContent).not.toContain("Filter items");
  expect(container.querySelector('[aria-label="Clear filter"]')).toBeNull();
}

it("has no Filter items control in an article's list", async () => {
  await render();
  expectNoListFilter();
  expect(rows()).toHaveLength(3);
  expect(route.state).toMatchObject({ entryId: "article", isFavorite: true });
});

vi.mock("../../hooks/useMissingFavorites", () => ({
  useMissingFavorites: () => [],
}));

it("preserves a Site's open Saved list when article color is removed", async () => {
  mocks.sites.sites = [
    {
      id: "example.org",
      __kind: "site" as const,
      title: "example.org",
      entryCount: 1,
      unreadCount: 0,
      savedCount: 0,
    },
  ] as never;
  const marked = { ...article, color: "blue" };
  mocks.sites.listSiteEntries.mockResolvedValue([marked]);
  await render({ collectionId: "example.org", filter: "saved" });
  expect(mocks.sites.listSiteEntries).toHaveBeenCalledOnce();
  const before = rows()[0];
  expect(before.getAttribute("data-bookmark-color")).toBe("blue");
  await act(async () =>
    mocks.callbacks.onBookmarkChanged({ ...marked, color: undefined } as never)
  );
  expect(rows()).toHaveLength(1);
  expect(rows()[0]).toBe(before);
  expect(before.getAttribute("data-bookmark-color") ?? "").toBe("");
  expect(mocks.sites.listSiteEntries).toHaveBeenCalledOnce();
  expect(route.state.collectionId).toBe("example.org");
});

it("updates the article bookmark label on assignment, recoloring, and removal", async () => {
  await render({ entryId: article.id, isFavorite: true });
  const row = rows()[0];
  expect(row.getAttribute("data-bookmark-color") ?? "").toBe("");
  const unmarkedLabel = row.textContent!;
  const labels = new Set([unmarkedLabel]);
  for (const color of ["blue", "red", "orange", "yellow", "green", "violet"]) {
    await act(async () =>
      mocks.callbacks.onBookmarkChanged({ ...article, color } as never)
    );
    expect(rows()[0]).toBe(row);
    expect(row.getAttribute("data-bookmark-color")).toBe(color);
    const label = row.textContent!;
    expect(label).toContain(article.title);
    expect(label.length).toBeGreaterThan(unmarkedLabel.length);
    expect(labels.has(label)).toBe(false);
    labels.add(label);
  }
  await act(async () =>
    mocks.callbacks.onBookmarkChanged({
      ...article,
      color: undefined,
    } as never)
  );
  expect(rows()[0]).toBe(row);
  expect(row.getAttribute("data-bookmark-color") ?? "").toBe("");
  expect(row.textContent).toBe(unmarkedLabel);
  expect(rows()).toHaveLength(3);
  expect(rows()[1].getAttribute("data-bookmark-color") ?? "").toBe("");
  expect(rows()[2].getAttribute("data-bookmark-color") ?? "").toBe("");
});

it("lists an empty Site while it is a favorite and opens its Settings", async () => {
  const site = {
    id: "empty.example",
    __kind: "site" as const,
    title: "empty.example",
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
  };
  mocks.sites.favoriteSites = [site];
  mocks.sites.listSiteEntries.mockResolvedValue([]);
  mocks.favoriteCollections = [{ type: "site", hostname: site.id }];
  const state = { collectionId: site.id, isFavorite: true };
  await render(state);
  expect(mocks.sites.listSiteEntries).toHaveBeenCalledWith(site.id, "unread");
  const settings =
    container.querySelector<HTMLButtonElement>(
      'button[data-testid="edit-collection"]'
    ) ??
    container.querySelector<HTMLButtonElement>(
      'button[data-testid="edit-collection"]'
    );
  expect(settings).not.toBeNull();
  await act(async () => settings!.click());
  expect(mocks.editSite).toHaveBeenCalledWith(site);
  expect(mocks.entries.listAllEntities).not.toHaveBeenCalled();
  // Without articles or a place in Favorites, the Site is nowhere.
  mocks.sites.favoriteSites = [];
  mocks.favoriteCollections = [];
  await render(state);
  expect(route.state.collectionId).toBe(ALL_ENTITIES.id);
  expect(mocks.entries.listAllEntities).toHaveBeenCalledOnce();
});

it.each(["feed", "topic", "site"] as const)(
  "selects a %s from the responsive header, loads its members, and opens only its own editor",
  async (kind) => {
    const feed: Feed = {
      __kind: "feed",
      articleView: null,
      id: "feed",
      title: "Feed",
      createdAt: "2026-01-01",
      url: "https://example.org/feed",
      members: [],
      isFavorite: false,
      entryCount: 1,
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
    mocks.feeds.feeds = [feed];
    mocks.topics.topics = [topic];
    mocks.sites.sites = [site];
    mocks.entries.listEntries.mockResolvedValue([article]);
    mocks.topics.listTopicEntities.mockResolvedValue([article]);
    mocks.sites.listSiteEntries.mockResolvedValue([article]);
    const collection = { feed, topic, site }[kind];
    await render({ collectionId: ALL_ENTITIES.id, filter: "saved" }, true);
    const openHeader = async () => {
      const combo = container.querySelector<HTMLElement>('[role="combobox"]')!;
      await act(async () =>
        combo.dispatchEvent(
          new MouseEvent("mousedown", { bubbles: true, button: 0 })
        )
      );
    };
    const option = (title: string) =>
      [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
        (entity) => entity.textContent === title
      )!;
    await openHeader();
    await act(async () => option(collection.title).click());
    expect(route.state).toEqual({ collectionId: collection.id });
    expect(rows().map((row) => row.textContent)).toEqual([article.title]);
    if (kind === "feed")
      expect(mocks.entries.listEntries).toHaveBeenCalledWith(feed, "saved");
    if (kind === "topic")
      expect(mocks.topics.listTopicEntities).toHaveBeenCalledWith(
        topic.id,
        "saved",
        "similarity"
      );
    if (kind === "site")
      expect(mocks.sites.listSiteEntries).toHaveBeenCalledWith(
        site.id,
        "saved"
      );

    await render(route.state);
    await act(async () =>
      container
        .querySelector<HTMLButtonElement>(
          'button[data-testid="edit-collection"]'
        )!
        .click()
    );
    for (const [editorKind, editor] of Object.entries({
      feed: mocks.editFeed,
      topic: mocks.editTopic,
      site: mocks.editSite,
    })) {
      if (editorKind === kind)
        expect(editor).toHaveBeenCalledExactlyOnceWith(collection);
      else expect(editor).not.toHaveBeenCalled();
    }

    await render(route.state, true);
    await openHeader();
    await act(async () => option("All Items").click());
    expect(route.state).toEqual({
      collectionId: ALL_ENTITIES.id,
    });
    expect(mocks.entries.listAllEntities).toHaveBeenLastCalledWith("saved");
  }
);

it("keeps Unread when entering a tag collection", async () => {
  mocks.tagEntries.mockResolvedValue([]);
  await render({ collectionId: "tag-a", filter: "unread" });
  expect(mocks.tagEntries).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    ["tag-a"],
    "unread"
  );
  expect(rows()).toHaveLength(0);
});

it("browses mixed tag intersections and retains membership through state and assignment updates", async () => {
  const annotation = { ...article.annotations[1], url: article.url };
  mocks.tagEntries.mockResolvedValue([article, annotation]);
  await render({ tagIds: ["tag-a", "tag-b"], filter: "all" });
  expect(mocks.tagEntries).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    ["tag-a", "tag-b"],
    "all"
  );
  expect(container.textContent).toContain("Research + Work");
  await act(async () => rows()[0].click());
  expect(route.state.tagIds).toEqual(["tag-a", "tag-b"]);
  await act(async () => {
    mocks.callbacks.onUnreadChanged([{ ...article, isUnread: false }] as never);
    mocks.callbacks.onBookmarkChanged({
      ...article,
      color: undefined,
    } as never);
    mocks.callbacks.onEmbeddingsChanged(undefined as never);
    mocks.callbacks.onFeedsRefreshed(undefined as never);
  });
  expect(rows()).toHaveLength(2);
  expect(mocks.tagEntries).toHaveBeenCalledOnce();
  await act(async () =>
    rows()[0].dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })
    )
  );
  expect(route.state.annotationId).toBe(annotation.id);
  expect(route.state.tagIds).toEqual(["tag-a", "tag-b"]);
  await selectFilter("saved");
  expect(mocks.tagEntries).toHaveBeenCalledTimes(2);
  expect(mocks.tagEntries).toHaveBeenLastCalledWith(
    expect.any(AbortSignal),
    ["tag-a", "tag-b"],
    "saved"
  );
});

it("shares the tag set with the hidden-sidebar header and immediately intersects each choice", async () => {
  await render({ tagIds: [], filter: "all" }, true);
  expect(mocks.tagEntries).toHaveBeenLastCalledWith(
    expect.any(AbortSignal),
    [],
    "all"
  );
  const combo = container.querySelector<HTMLElement>('[role="combobox"]')!;
  expect(combo.getAttribute("aria-label")).toMatch(/\S/);
  await act(async () =>
    combo.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    )
  );
  const option = (name: string) =>
    [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (entity) => entity.textContent === name
    )!;
  await act(async () => option("Research").click());
  expect(route.state).toEqual({ collectionId: "tag-a" });
  await act(async () => option("Work").click());
  expect(route.state.tagIds).toEqual(["tag-a", "tag-b"]);
  expect(mocks.tagEntries).toHaveBeenLastCalledWith(
    expect.any(AbortSignal),
    ["tag-a", "tag-b"],
    "all"
  );
  expect(option("Research").getAttribute("aria-selected")).toBe("true");
  await act(async () => option("Research").click());
  expect(route.state).toEqual({ collectionId: "tag-b" });
  await act(async () => option("Work").click());
  expect(route.state.tagIds).toEqual([]);
});

it("updates renamed or missing labels without reloading the active list", async () => {
  await render({ collectionId: "tag-a", filter: "all" });
  mocks.tagContext.tags = [
    { id: "tag-a", title: "Renamed", __kind: "tag" as const },
  ];
  await act(async () => route.selectEntity(article));
  expect(container.textContent).toContain("Renamed");
  expect(mocks.tagEntries).toHaveBeenCalledOnce();
  // A missing Tag stays named among several, and opens All Items by itself.
  await act(async () => route.selectTags(["tag-a", "tag-b"]));
  expect(container.textContent).toContain("Renamed + Unavailable Tag");
  mocks.tagContext.tags = [];
  await act(async () => route.selectTags(["tag-a"]));
  expect(route.state).toEqual({ collectionId: ALL_ENTITIES.id });
  expect(mocks.entries.listAllEntities).toHaveBeenLastCalledWith("all");
});

it("ignores a superseded tag query", async () => {
  let oldResult!: (value: ListEntity[]) => void;
  mocks.tagEntries.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        oldResult = resolve;
      })
  );
  await render({ collectionId: "tag-a", filter: "all" });
  await act(async () => route.selectTags(["tag-b"]));
  await act(async () =>
    oldResult([{ ...article, id: "old", title: "Old result" }])
  );
  expect(rows().map((row) => row.textContent)).toEqual(["Pinned article"]);
  expect(mocks.tagEntries).toHaveBeenCalledTimes(2);
});

it("opens a tag's context menu inside the responsive selector without selecting the tag or adding an actions button", async () => {
  await render({ collectionId: "tag-a", filter: "all" }, true);
  const combo = container.querySelector<HTMLElement>('[role="combobox"]')!;
  await act(async () =>
    combo.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    )
  );
  const option = [
    ...document.querySelectorAll<HTMLElement>('[role="option"]'),
  ].find((entity) => entity.textContent === "Research")!;
  const event = new MouseEvent("contextmenu", {
    bubbles: true,
    cancelable: true,
  });
  await act(async () => {
    option.dispatchEvent(event);
  });
  expect(event.defaultPrevented).toBe(true);
  expect(document.querySelector("[data-tag-action]")).toBeNull();
  expect(route.state).toEqual({ collectionId: "tag-a" });
});

it("keeps the list when one of two Tags is deleted, and opens All Items when the open Tag is", async () => {
  await render({
    tagIds: ["tag-a", "tag-b"],
    filter: "unread",
    entryId: article.id,
  });
  expect(rows()).toHaveLength(1);
  await act(async () =>
    route.replaceTagSelection(
      route.state.tagIds!.filter((id) => id !== "tag-a")
    )
  );
  expect(route.state.collectionId).toBe("tag-b");
  expect(route.state.tagIds).toBeUndefined();
  expect(route.state.entryId).toBe(article.id);
  expect(rows()).toHaveLength(1);
  expect(mocks.tagEntries).toHaveBeenCalledOnce();
  await act(async () => route.replaceTagSelection([]));
  expect(route.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: article.id,
  });
  expect(mocks.entries.listAllEntities).toHaveBeenCalledOnce();
  expect(rows()).toHaveLength(0);
});

it("discards a pending membership result when deletion changes selection", async () => {
  let oldResult!: (value: ListEntity[]) => void;
  mocks.tagEntries.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        oldResult = resolve;
      })
  );
  await render({ collectionId: "tag-a", filter: "all" });
  await act(async () => route.replaceTagSelection([]));
  await act(async () =>
    oldResult([{ ...article, id: "old", title: "Old result" }])
  );
  expect(rows()).toHaveLength(0);
  expect(mocks.tagEntries).toHaveBeenCalledOnce();
});

it("retains the list and reader when merged selections collapse to the survivor", async () => {
  await render({
    tagIds: ["tag-a", "tag-b"],
    filter: "all",
    entryId: article.id,
  });
  await act(async () => route.replaceTagSelection(["tag-b"]));
  expect(rows()).toHaveLength(1);
  expect(route.state.entryId).toBe(article.id);
  expect(mocks.tagEntries).toHaveBeenCalledOnce();
  await act(async () => route.selectTags(["tag-b"]));
  expect(mocks.tagEntries).toHaveBeenCalledTimes(2);
  expect(mocks.tagEntries).toHaveBeenLastCalledWith(
    expect.any(AbortSignal),
    ["tag-b"],
    "all"
  );
});

it("shows nested favorite headings in the hidden-sidebar header and opens descendants by typed identity", async () => {
  mocks.favoriteHierarchy = [
    {
      reference: { type: "group", id: "g" },
      title: "Research",
      unreadCount: 0,
      savedCount: 0,
      children: [
        {
          reference: { type: "group", id: "nested" },
          title: "Background",
          unreadCount: 0,
          savedCount: 0,
          children: [
            {
              reference: { type: "entry", id: article.id },
              title: article.title,
              unreadCount: 0,
              savedCount: 0,
              target: {
                ...article,
                entryCount: 0,
                unreadCount: 0,
                savedCount: 0,
              },
            },
          ],
        },
      ],
    },
  ];
  await render({ collectionId: ALL_ENTITIES.id }, true);
  const combo = container.querySelector<HTMLElement>('[role="combobox"]')!;
  await act(async () =>
    combo.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    )
  );
  const list = document.querySelector('[role="listbox"]')!;
  expect(list.textContent).toContain("ResearchBackgroundPinned article");
  const option = [
    ...list.querySelectorAll<HTMLElement>('[role="option"]'),
  ].find((item) => item.textContent === article.title)!;
  await act(async () => option.click());
  expect(route.state.isFavorite).toBe(true);
  expect(route.state.entryId).toBe(article.id);
  await act(async () =>
    combo.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    )
  );
  const selected = [
    ...document.querySelectorAll<HTMLElement>('[role="option"]'),
  ].find((item) => item.textContent === article.title)!;
  expect(selected.getAttribute("aria-selected")).toBe("true");
});

for (const scope of ["article", "all", "feed", "topic", "tags"] as const) {
  it(`replaces and clears selected annotation routes without adding history in ${scope} scope`, async () => {
    const annotation = { ...article.annotations[1], url: article.url };
    const replacement = { ...annotation, id: "replacement", color: "blue" };
    const members = [article, annotation];
    mocks.entries.listAllEntities.mockResolvedValue(members);
    mocks.entries.listEntries.mockResolvedValue(members);
    mocks.topics.listTopicEntities.mockResolvedValue(members);
    mocks.tagEntries.mockResolvedValue(members);
    mocks.feeds.feeds = [
      {
        __kind: "feed",
        articleView: null,
        id: "feed",
        title: "Feed",
        url: "https://example.org/feed",
        createdAt: "2026-01-01",
        isFavorite: false,
        members: [],
        entryCount: 2,
        unreadCount: 1,
        savedCount: 0,
      },
    ] as Feed[];
    mocks.topics.topics = [
      {
        __kind: "topic",
        threshold: null,
        id: "topic",
        title: "Topic",
        createdAt: "2026-01-01",
        isFavorite: false,
        members: [],
        entryCount: 2,
        unreadCount: 1,
        savedCount: 0,
      },
    ] as Topic[];
    const context =
      scope === "article"
        ? { isFavorite: true }
        : scope === "all"
          ? { collectionId: ALL_ENTITIES.id }
          : scope === "feed"
            ? { collectionId: "feed" }
            : scope === "tags"
              ? { collectionId: "tag-a" }
              : { collectionId: "topic" };
    const initial = {
      ...context,
      entryId: article.id,
      url: article.url,
      mimeType: "text/html",
    };
    await render({ ...initial, filter: "saved" });
    await act(async () => route.selectAnnotation(annotation));
    const selected = { ...route.state };
    article.annotations[1] = replacement;
    await act(async () =>
      mocks.callbacks.onAnnotationReplaced({
        oldId: annotation.id,
        entity: replacement,
      } as never)
    );
    expect(route.state).toEqual({ ...selected, annotationId: replacement.id });
    expect(
      rows().some(
        (row) =>
          row.textContent === annotation.title &&
          row.classList.contains("Mui-selected")
      )
    ).toBe(true);
    await act(async () => route.goBack());
    expect(route.state).toEqual(initial);
    await act(async () => route.goForward());
    expect(route.state.annotationId).toBe(replacement.id);
    article.annotations = article.annotations.filter(
      (a) => a.id !== replacement.id
    );
    await act(async () =>
      mocks.callbacks.onAnnotationDeleted(replacement.id as never)
    );
    expect(route.state).toEqual({ ...selected, annotationId: undefined });
    expect(rows()[0].classList.contains("Mui-selected")).toBe(true);
    await act(async () => route.goBack());
    expect(route.state).toEqual(initial);
    await act(async () => route.goForward());
    expect(route.state.annotationId).toBeUndefined();
    if (scope !== "article") {
      expect(
        mocks.entries.listAllEntities.mock.calls.length +
          mocks.entries.listEntries.mock.calls.length +
          mocks.topics.listTopicEntities.mock.calls.length +
          mocks.tagEntries.mock.calls.length
      ).toBe(1);
    }
  });

  it(`ignores unselected and late annotation events in ${scope} scope`, async () => {
    const annotation = { ...article.annotations[1], url: article.url };
    const other = { ...article.annotations[0], url: article.url };
    const members = [article, annotation, other];
    mocks.entries.listAllEntities.mockResolvedValue(members);
    mocks.entries.listEntries.mockResolvedValue(members);
    mocks.topics.listTopicEntities.mockResolvedValue(members);
    mocks.tagEntries.mockResolvedValue(members);
    mocks.feeds.feeds = [
      {
        __kind: "feed",
        articleView: null,
        id: "feed",
        title: "Feed",
        url: "https://example.org/feed",
        createdAt: "2026-01-01",
        isFavorite: false,
        members: [],
        entryCount: 2,
        unreadCount: 1,
        savedCount: 0,
      },
    ] as Feed[];
    mocks.topics.topics = [
      {
        __kind: "topic",
        threshold: null,
        id: "topic",
        title: "Topic",
        createdAt: "2026-01-01",
        isFavorite: false,
        members: [],
        entryCount: 2,
        unreadCount: 1,
        savedCount: 0,
      },
    ] as Topic[];
    const context =
      scope === "article"
        ? { isFavorite: true }
        : scope === "all"
          ? { collectionId: ALL_ENTITIES.id }
          : scope === "feed"
            ? { collectionId: "feed" }
            : scope === "tags"
              ? { collectionId: "tag-a" }
              : { collectionId: "topic" };
    await render({
      ...context,
      entryId: article.id,
      annotationId: annotation.id,
      url: article.url,
      filter: "saved",
    });
    const removed = mocks.callbacks.onAnnotationDeleted;
    const replaced = mocks.callbacks.onAnnotationReplaced;
    const selected = { ...route.state };
    await act(async () =>
      replaced({
        oldId: other.id,
        entity: { ...other, id: "other-new" },
      } as never)
    );
    await act(async () => removed(other.id as never));
    expect(route.state).toEqual(selected);
    await act(async () => route.selectAnnotation(other));
    const newer = { ...route.state };
    await act(async () =>
      replaced({
        oldId: annotation.id,
        entity: { ...annotation, id: "late-new" },
      } as never)
    );
    await act(async () => removed(annotation.id as never));
    expect(route.state).toEqual(newer);
  });
}

it("retains the current filter through Topic/article Back and Forward without adding filter history", async () => {
  const second = {
    ...article,
    id: "second",
    title: "Second article",
    isUnread: true,
  };
  mocks.topics.topics = [
    {
      __kind: "topic",
      threshold: null,
      id: "topic",
      title: "Topic",
      createdAt: "2026-01-01",
      isFavorite: false,
      members: [],
      entryCount: 2,
      unreadCount: 1,
      savedCount: 0,
    },
  ] as Topic[];
  mocks.topics.listTopicEntities.mockResolvedValue([article, second]);
  await render({ collectionId: "topic" });
  await act(async () => route.selectEntity(article));
  const firstSelection = { ...route.state };
  await act(async () =>
    mocks.callbacks.onUnreadChanged([
      { ...article, isUnread: false },
      { ...second, isUnread: false },
    ] as never)
  );
  expect(rows()).toHaveLength(2);
  for (const id of [article.id, second.id]) {
    expect(
      container
        .querySelector(`[data-status-id="${id}"]`)
        ?.getAttribute("data-unread")
    ).toBe("false");
  }
  await selectFilter("all");
  expect(route.state).toEqual(firstSelection);
  await act(async () => route.selectEntity(second));
  await selectFilter("saved");
  await act(async () => route.goBack());
  expect(route.state).toEqual(firstSelection);
  expect(mocks.topics.listTopicEntities).toHaveBeenLastCalledWith(
    "topic",
    "saved",
    expect.anything()
  );
  await act(async () => route.goBack());
  expect(route.state).toEqual({ collectionId: "topic" });
  await selectFilter("unread");
  await act(async () => route.goForward());
  expect(route.state).toEqual(firstSelection);
  expect(mocks.topics.listTopicEntities).toHaveBeenLastCalledWith(
    "topic",
    "unread",
    expect.anything()
  );
  await act(async () => route.goForward());
  expect(route.state.entryId).toBe(second.id);
  expect(route.state).not.toHaveProperty("filter");
});

it("scrolls only once on Back/Forward, never on clicks or article updates", async () => {
  await render();
  expect(mocks.scrollIntoView).not.toHaveBeenCalled();
  await act(async () => rows()[1].click());
  await act(async () => rows()[2].click());
  expect(mocks.scrollIntoView).not.toHaveBeenCalled();
  await act(async () => route.goBack());
  expect(mocks.scrollIntoView).toHaveBeenLastCalledWith({
    index: 1,
    behavior: "auto",
  });
  expect(mocks.scrollIntoView).toHaveBeenCalledTimes(1);
  await act(async () => route.replaceUrl("https://example.org/resolved"));
  await act(async () =>
    mocks.callbacks.onUnreadChanged([{ ...article, isUnread: false }] as never)
  );
  expect(mocks.scrollIntoView).toHaveBeenCalledTimes(1);
  await act(async () => route.goForward());
  expect(mocks.scrollIntoView).toHaveBeenLastCalledWith({
    index: 2,
    behavior: "auto",
  });
  expect(mocks.scrollIntoView).toHaveBeenCalledTimes(2);
});

it("waits for a restored collection to load before scrolling without focusing", async () => {
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await render({ collectionId: ALL_ENTITIES.id, filter: "all" });
  await act(async () => route.selectEntity(article));
  await act(async () =>
    route.selectFavorite({
      ...article,
      entryCount: 0,
      unreadCount: 0,
      savedCount: 0,
    })
  );
  let resolve!: (entries: Article[]) => void;
  mocks.entries.listAllEntities.mockImplementationOnce(
    () =>
      new Promise<Article[]>((done) => {
        resolve = done;
      })
  );
  await act(async () => route.goBack());
  expect(mocks.scrollIntoView).not.toHaveBeenCalled();
  await act(async () => resolve([article]));
  expect(mocks.scrollIntoView).toHaveBeenCalledExactlyOnceWith({
    index: 0,
    behavior: "auto",
  });
});

it("does not scroll later when a history-restored selection was filtered out", async () => {
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await render({ collectionId: ALL_ENTITIES.id, filter: "all" });
  await act(async () => route.selectEntity(article));
  await act(async () => route.selectEntity({ ...article, id: "other" }));
  mocks.entries.listAllEntities.mockResolvedValue([]);
  await selectFilter("saved");
  await act(async () => route.goBack());
  expect(mocks.scrollIntoView).not.toHaveBeenCalled();
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await selectFilter("all");
  expect(mocks.scrollIntoView).not.toHaveBeenCalled();
});

it.each([
  ["indexing off", "disabled"],
  ["indexing on", "available"],
])("has no Filter items control with %s", async (_name, state) => {
  mocks.embeddingState = state;
  mocks.indexState = state === "disabled" ? "off" : "ready";
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await render({ collectionId: ALL_ENTITIES.id, filter: "all" });
  expectNoListFilter();
  expect(
    container.querySelector('[data-testid="entity-list-header"] input')
  ).toBeNull();
  expect(mocks.tagEntries).not.toHaveBeenCalled();
});

it("discards a superseded collection result after navigating to another collection", async () => {
  mocks.embeddingState = "available";
  mocks.indexState = "ready";
  const other = { ...article, id: "other", title: "Other", tagIds: ["tag-a"] };
  mocks.feeds.feeds = [
    {
      __kind: "feed",
      articleView: null,
      id: "feed",
      title: "Feed",
      url: "https://example.org/feed",
      members: [],
      createdAt: "2026-01-01",
      entryCount: 1,
      unreadCount: 1,
      savedCount: 0,
      isFavorite: false,
    },
  ];
  mocks.entries.listEntries.mockResolvedValue([other]);
  let resolveOld!: (value: ListEntity[]) => void;
  mocks.entries.listAllEntities.mockImplementationOnce(
    () =>
      new Promise<ListEntity[]>((resolve) => {
        resolveOld = resolve;
      })
  );
  await render({ collectionId: ALL_ENTITIES.id, filter: "all" });
  expect(resolveOld).toBeTypeOf("function");
  await act(async () => route.selectCollection(mocks.feeds.feeds[0]));
  expect(rows().map((row) => row.textContent)).toEqual(["Other"]);
  await act(async () => resolveOld([{ ...article, tagIds: ["tag-a"] }]));
  expect(rows().map((row) => row.textContent)).toEqual(["Other"]);
  expect(mocks.tagEntries).not.toHaveBeenCalled();
  expect(route.state.collectionId).toBe("feed");
  await vi.waitFor(() =>
    expect(mocks.saveViewState.mock.lastCall?.[1]).toMatchObject({
      route: { collectionId: "feed" },
      anchor: other.id,
    })
  );
});

it("saves the displayed viewport with selection and without the article body", async () => {
  const second = { ...article, id: "second", title: "Second" };
  const third = { ...article, id: "third", title: "Third" };
  mocks.entries.listAllEntities.mockResolvedValue([article, second, third]);

  await render({
    collectionId: ALL_ENTITIES.id,
    filter: "all",
    entryId: second.id,
  });
  await vi.waitFor(() => expect(mocks.saveViewState).toHaveBeenCalled());

  const [, saved] = mocks.saveViewState.mock.lastCall!;
  expect(saved).toMatchObject({
    route: { collectionId: ALL_ENTITIES.id },
    filter: "all",
    selection: { articleId: second.id },
    anchor: article.id,
  });
  expect(saved.rows.map((row: { id: string }) => row.id)).toEqual([
    article.id,
    second.id,
  ]);
  expect(saved.rows[0]).toMatchObject({
    articleId: article.id,
    kind: "entry",
    title: article.title,
    host: "example.org",
  });
  expect(saved.rows[0]).not.toHaveProperty("content");
  expect(saved.rows[0]).not.toHaveProperty("url");
});

it("keeps a live Topic list and its sort when similarity ranking becomes available", async () => {
  const topic = {
    __kind: "topic" as const,
    threshold: null,
    id: "topic",
    title: "Topic",
    createdAt: "2026-01-01",
    members: [],
    isFavorite: false,
    entryCount: 1,
    unreadCount: 0,
    savedCount: 0,
  };
  mocks.topics.topics = [topic];
  mocks.topics.listTopicEntities.mockResolvedValue([article]);
  const scope = { collectionId: topic.id, filter: "all" as const };
  mocks.indexState = "not_built";
  await render(scope);
  expect(mocks.topics.listTopicEntities).not.toHaveBeenCalled();
  mocks.indexState = "ready";
  await render(scope);
  expect(mocks.topics.listTopicEntities).toHaveBeenCalledExactlyOnceWith(
    topic.id,
    "all",
    "timestamp"
  );
  const firstRow = rows()[0];

  mocks.indexState = "preparing";
  await render(scope);
  expect(rows()[0]).toBe(firstRow);
  mocks.indexState = "ready";
  await render(scope);
  expect(rows()[0]).toBe(firstRow);
  expect(mocks.topics.listTopicEntities).toHaveBeenLastCalledWith(
    topic.id,
    "all",
    "timestamp"
  );
});

it("groups a date-ordered list under headings outside the row sequence", async () => {
  const dated = (id: string, date: Date | undefined) => ({
    ...article,
    id,
    title: id,
    createdAt: date?.toISOString() ?? "",
  });
  mocks.entries.listAllEntities.mockResolvedValue([
    dated("late", new Date(2025, 5, 2, 0, 0, 1)),
    dated("early", new Date(2025, 5, 1, 23, 59, 59)),
    dated("same", new Date(2025, 5, 1, 8)),
    dated("old", new Date(2024, 5, 1, 8)),
    dated("none", undefined),
  ]);
  await render({ collectionId: ALL_ENTITIES.id, filter: "all" });
  const headings = () =>
    [...container.querySelectorAll("h3")].map((heading) => heading.textContent);
  expect(headings()).toHaveLength(4);
  expect(headings()[0]).toContain("2025");
  expect(headings()[2]).toContain("2024");
  expect(headings()[3]).toBe("Undated");
  expect(rows().map((row) => row.textContent)).toEqual([
    "late",
    "early",
    "same",
    "old",
    "none",
  ]);
  expect(rows().every((row) => row.tabIndex <= 0)).toBe(true);
  expect(container.querySelector("h3")?.hasAttribute("tabindex")).toBe(false);
});

it("shows the Sidebar toggle in the hidden-Sidebar header and shows the Sidebar", async () => {
  appearance.showSidebar = false;
  appearance.setShowSidebar.mockClear();
  await render({ collectionId: ALL_ENTITIES.id }, true);
  const toggle = container.querySelector<HTMLButtonElement>(
    '[data-testid="sidebar-toggle"]'
  )!;
  const refresh = container.querySelector(
    '[data-testid="refresh-collection"]'
  )!;
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(toggle.closest("[data-toolbar-group]")).toBe(
    refresh.closest("[data-toolbar-group]")
  );
  await act(async () => toggle.click());
  expect(appearance.setShowSidebar).toHaveBeenCalledWith(true);
  appearance.showSidebar = true;
});

it("keeps the collection Edit button apart from the hidden-Sidebar button group", async () => {
  const site = emptySite("edit.example");
  mocks.sites.sites = [site];
  mocks.sites.listSiteEntries.mockResolvedValue([]);
  await render({ collectionId: site.id }, true);
  const edit = container.querySelector<HTMLButtonElement>(
    '[data-testid="edit-collection"]'
  )!;
  const refresh = container.querySelector(
    '[data-testid="refresh-collection"]'
  )!;
  const add = container.querySelector('[data-testid="sidebar-add"]')!;
  expect(add.closest("[data-toolbar-group]")).toBe(
    refresh.closest("[data-toolbar-group]")
  );
  expect(edit.closest("[data-toolbar-group]")).not.toBe(
    refresh.closest("[data-toolbar-group]")
  );
  await act(async () => edit.click());
  expect(mocks.editSite).toHaveBeenCalledWith(site);
});

it("offers an Edit button in a Tag list that opens the Tag's editor", async () => {
  await render({ collectionId: "tag-a", filter: "all" }, true);
  const edit = container.querySelector<HTMLButtonElement>(
    '[data-testid="edit-collection"]'
  )!;
  expect(document.querySelector('[role="dialog"]')).toBeNull();
  await act(async () => edit.click());
  expect(
    document.querySelector('[role="dialog"]')?.getAttribute("aria-label")
  ).toBe("Edit Research");
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('[data-testid="close-tag-dialog"]')!
      .click()
  );
  expect(document.querySelector('[role="dialog"]')).toBeNull();
});

it("offers no Edit button when several Tags or none are selected", async () => {
  await render({ tagIds: ["tag-a", "tag-b"], filter: "all" }, true);
  expect(container.querySelector('[data-testid="edit-collection"]')).toBeNull();
  await act(async () => route.selectTags([]));
  expect(container.querySelector('[data-testid="edit-collection"]')).toBeNull();
});

it("names a Smart Folder's Edit button View criteria only in a read-only library", async () => {
  library.folderIds = ["folder"];
  const label = () =>
    container
      .querySelector('[data-testid="edit-collection"]')
      ?.getAttribute("aria-label");
  await render({ collectionId: "folder" }, true);
  expect(label()).toBe("Edit Smart Folder…");
  library.readOnly = true;
  await render({ collectionId: "folder" }, true);
  expect(label()).toBe("View criteria…");
  library.readOnly = false;
  library.folderIds = [];
});

const problem = () =>
  container
    .querySelector('[data-testid="index-notice"]')
    ?.getAttribute("data-problem");
const readError = () => container.querySelector('[data-testid="read-error"]');
const allItems = { collectionId: ALL_ENTITIES.id, filter: "all" as const };

it.each(["preparing", "not_built", "failed"])(
  "explains an index that is %s instead of reading or showing an empty list",
  async (state) => {
    mocks.entries.listAllEntities.mockResolvedValue([article]);
    // The first list of a starting window has its own progress.
    mocks.indexState = "failed";
    await render(allItems);
    mocks.indexState = state;
    await render(allItems);
    expect(problem()).toBe(state);
    expect(container.textContent).not.toContain("No items");
    expect(mocks.entries.listAllEntities).not.toHaveBeenCalled();

    mocks.indexState = "ready";
    await render(allItems);
    expect(problem()).toBeUndefined();
    expect(rows()).toHaveLength(1);
    expect(mocks.sink.pushError).not.toHaveBeenCalled();
  }
);

it("starts with the progress of the first list and no notice, then loads or explains it", async () => {
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  mocks.indexState = "preparing";
  await render(allItems);
  expect(container.textContent).toContain("Initializing list…");
  expect(problem()).toBeUndefined();
  mocks.indexState = "failed";
  await render(allItems);
  expect(container.textContent).not.toContain("Initializing list…");
  expect(problem()).toBe("failed");
});

it("keeps the open list, but not another one, when the index becomes unavailable", async () => {
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await render(allItems);
  expect(rows()).toHaveLength(1);
  mocks.indexState = "failed";
  await render(allItems);
  expect(rows()).toHaveLength(1);
  expect(problem()).toBe("failed");
  await selectFilter("saved");
  expect(rows()).toHaveLength(0);
  expect(container.textContent).not.toContain("No saved items");
});

it("shows an article's items without the index", async () => {
  mocks.indexState = "failed";
  await render();
  expect(rows()).toHaveLength(3);
  expect(problem()).toBeUndefined();
});

it("marks a list incomplete only for the part it needs, and reads it again when that is built", async () => {
  mocks.entries.listAllEntities.mockResolvedValue([]);
  mocks.missing = "rows";
  await render(allItems);
  expect(problem()).toBe("incomplete");
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  mocks.missing = "vectors";
  await render(allItems);
  expect(problem()).toBeUndefined();
  expect(rows()).toHaveLength(1);
});

it("keeps a Topic marked incomplete until its vectors are built", async () => {
  mocks.topics.listTopicEntities.mockResolvedValue([article]);
  mocks.topics.topics = [
    {
      __kind: "topic",
      threshold: null,
      id: "topic",
      title: "Topic",
      createdAt: "2026-01-01",
      members: [],
      isFavorite: false,
      entryCount: 1,
      unreadCount: 0,
      savedCount: 0,
    },
  ];
  mocks.missing = "vectors";
  await render({ collectionId: "topic", filter: "all" });
  expect(problem()).toBe("incomplete");
  expect(rows()).toHaveLength(1);
});

it("reports a failed read with Retry and keeps the rows of the same list", async () => {
  const failure = new Error("fixture read failure");
  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await render(allItems);
  mocks.entries.listAllEntities.mockRejectedValue(failure);
  await act(async () => mocks.callbacks.onFeedsRefreshed(undefined as never));
  expect(readError()).not.toBeNull();
  expect(rows()).toHaveLength(1);
  expect(mocks.sink.pushError).toHaveBeenCalledExactlyOnceWith(
    failure,
    "index-read"
  );

  await selectFilter("saved");
  expect(readError()).not.toBeNull();
  expect(rows()).toHaveLength(0);
  expect(container.textContent).not.toContain("No saved items");

  mocks.entries.listAllEntities.mockResolvedValue([article]);
  await act(async () =>
    readError()!
      .querySelector<HTMLButtonElement>('[data-testid="retry-read"]')!
      .click()
  );
  expect(readError()).toBeNull();
  expect(rows()).toHaveLength(1);
});

it("looks for a Collection in Favorites, then in its own place, then opens All Items", async () => {
  const feed: Feed = {
    __kind: "feed",
    articleView: null,
    id: "feed",
    title: "Feed",
    url: "https://example.org/feed",
    members: [],
    createdAt: "2026-01-01",
    entryCount: 1,
    unreadCount: 1,
    savedCount: 0,
    isFavorite: true,
  };
  mocks.feeds.feeds = [feed];
  mocks.entries.listEntries.mockResolvedValue([article]);
  const state = { collectionId: "feed", isFavorite: true, entryId: "other" };
  mocks.favoriteCollections = [{ type: "feed", id: "feed" }];
  await render(state);
  expect(mocks.entries.listEntries).toHaveBeenCalledOnce();
  mocks.favoriteCollections = [];
  await render(state);
  expect(route.state).toEqual(state);
  expect(mocks.entries.listEntries).toHaveBeenCalledOnce();
  mocks.feeds.feeds = [];
  await render(state);
  expect(route.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: "other",
  });
  expect(mocks.entries.listAllEntities).toHaveBeenCalledOnce();
});

it("returns to a Smart Folder, and lists All Items beside its article once it is removed", async () => {
  library.folderIds = ["folder"];
  platform.evaluateSmartFolder.mockResolvedValue({ entities: [article] });
  await render({ collectionId: "folder", isFavorite: true, filter: "all" });
  await act(async () => rows()[0].click());
  await act(async () => route.selectCollection(ALL_ENTITIES));
  await act(async () => route.selectEntity({ ...article, id: "other" }));
  await act(async () => route.goBack());
  expect(route.state).toMatchObject({
    collectionId: "folder",
    isFavorite: true,
    entryId: "article",
  });
  await act(async () => route.goForward());
  library.folderIds = [];
  await act(async () => route.goBack());
  expect(route.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: "article",
  });
});

it("lists All Items on returning to an article that has left Favorites", async () => {
  await render();
  await act(async () => route.selectEntity({ ...article, id: "other" }));
  expect(route.state.collectionId).toBe(ALL_ENTITIES.id);
  await act(async () => route.goBack());
  expect(route.state).toMatchObject({ entryId: "article", isFavorite: true });
  await act(async () => route.goForward());
  mocks.favorites = [];
  await act(async () => route.goBack());
  expect(route.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: "article",
  });
  expect(route.state.isFavorite).toBeUndefined();
});

it("keeps the list of an article removed from Favorites while its annotations are selected", async () => {
  await render();
  mocks.favorites = [];
  await act(async () => rows()[1].click());
  await act(async () => rows()[2].click());
  expect(rows()).toHaveLength(3);
  expect(route.state).toMatchObject({
    entryId: "article",
    annotationId: "late",
    isFavorite: true,
  });
});
