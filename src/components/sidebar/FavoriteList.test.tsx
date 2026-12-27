import { act } from "react";
import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { NavigationState, Topic } from "../../types";
import FavoriteList from "./FavoriteList";

const mocks = vi.hoisted(() => ({
  countKind: null as "unread" | null,
  selectFavorite: vi.fn(),
  state: {} as NavigationState,
  favoriteId: undefined as string | undefined,
}));

vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("./FavoriteTree", () => ({
  default: ({
    nodes,
    renderSection,
    renderTarget,
  }: {
    nodes: import("../../utils/projectFavoriteTree").ResolvedFavoriteNode[];
    renderTarget: (
      node: import("../../utils/projectFavoriteTree").ResolvedFavoriteNode
    ) => ReactNode;
    renderSection: (rows: ReactNode, header: object) => ReactNode;
  }) => renderSection(nodes.map(renderTarget), {}),
}));
vi.mock("../../hooks/useAbortController", () => ({
  default: () => [undefined, { current: new AbortController() }],
}));
vi.mock("../../hooks/useFeeds", () => ({
  useFeeds: () => ({ loadingFeedIds: new Set<string>() }),
}));
vi.mock("../../hooks/useRouter", () => ({
  default: () => ({
    selectFavorite: mocks.selectFavorite,
    state: mocks.state,
  }),
}));
vi.mock("../../hooks/useOpenCollection", () => ({
  useOpenCollection: () => ({ favoriteId: mocks.favoriteId }),
}));
vi.mock("../../hooks/useAllEntitiesCounts", () => ({
  useAllEntitiesCounts: () => undefined,
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: mocks.countKind }),
}));
vi.mock("./ExpandableList", () => ({
  default: ({ children, count }: { children: ReactNode; count: number }) => (
    <div data-count={count}>{children}</div>
  ),
}));
vi.mock("./SidebarEntity", () => ({
  default: ({
    collection,
    onSelectCollection,
    renderSecondaryAction,
    selected,
  }: {
    collection: { title: string };
    onSelectCollection: (value: unknown) => void;
    renderSecondaryAction?: unknown;
    selected?: boolean;
  }) => (
    <button
      data-collection-title={collection.title}
      data-count={!!renderSecondaryAction}
      aria-pressed={!!selected}
      onClick={() => onSelectCollection(collection)}
    />
  ),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const favorites: Topic[] = [
  {
    __kind: "topic",
    threshold: null,
    members: [],
    isFavorite: true,
    id: "zulu",
    title: "Zulu",
    createdAt: "2026-01-01T00:00:00Z",
    entryCount: 1,
    unreadCount: 2,
    savedCount: 0,
  },
  {
    __kind: "topic",
    threshold: null,
    members: [],
    isFavorite: true,
    id: "alpha",
    title: "Alpha",
    createdAt: "2026-01-01T00:00:00Z",
    entryCount: 1,
    unreadCount: 1,
    savedCount: 0,
  },
];

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;

beforeEach(() => {
  mocks.countKind = null;
  mocks.state = {};
  mocks.favoriteId = undefined;
  vi.clearAllMocks();
  container = document.createElement("div");
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
});

it("renders favorited collections in name order", async () => {
  await act(async () => {
    root.render(
      <FavoriteList isExpanded favorites={favorites} onClickHeader={vi.fn()} />
    );
  });

  expect(
    [...container.firstElementChild!.children].map((element) =>
      element.getAttribute("data-collection-title")
    )
  ).toEqual(["Alpha", "Zulu"]);
});

it("sorts article favorites at zero, displays no count, and opens the article", async () => {
  mocks.countKind = "unread";
  mocks.state = { entryId: "article", isFavorite: true };
  mocks.favoriteId = "article";
  const article = {
    __kind: "entry" as const,
    id: "article",
    title: "Article",
    color: null,
    url: "https://example.org",
    createdAt: "2026-10-29",

    isUnread: true,
    isFavorite: true,
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
  };
  await act(async () =>
    root.render(
      <FavoriteList
        isExpanded
        favorites={[...favorites, article]}
        onClickHeader={vi.fn()}
      />
    )
  );
  expect(
    [...container.querySelectorAll("[data-collection-title]")].map((node) =>
      node.getAttribute("data-collection-title")
    )
  ).toEqual(["Zulu", "Alpha", "Article"]);
  const button = container.querySelector<HTMLButtonElement>(
    '[data-collection-title="Article"]'
  )!;
  expect(button.dataset.count).toBe("false");
  expect(button.getAttribute("aria-pressed")).toBe("true");
  await act(async () => button.click());
  expect(mocks.selectFavorite).toHaveBeenCalledWith(article);
});

it("sorts favorited Sites with other favorites and opens the Site", async () => {
  const site = {
    id: "example.com",
    __kind: "site" as const,
    title: "example.com",
    entryCount: 8,
    unreadCount: 5,
    savedCount: 0,
  };
  mocks.countKind = "unread";
  mocks.state = { collectionId: site.id, isFavorite: true };
  mocks.favoriteId = site.id;
  await act(async () =>
    root.render(
      <FavoriteList
        isExpanded
        favorites={[...favorites, site]}
        onClickHeader={vi.fn()}
      />
    )
  );
  expect(
    [...container.querySelectorAll("[data-collection-title]")].map((node) =>
      node.getAttribute("data-collection-title")
    )
  ).toEqual(["example.com", "Zulu", "Alpha"]);
  const button = container.querySelector<HTMLButtonElement>(
    '[data-collection-title="example.com"]'
  )!;
  expect(button.getAttribute("aria-pressed")).toBe("true");
  expect(button.dataset.count).toBe("true");
  await act(async () => button.click());
  expect(mocks.selectFavorite).toHaveBeenCalledWith(site);
});

it("counts matching favorites at every depth, without folders", async () => {
  const [zulu, alpha] = favorites;
  const leaf = (target: Topic) => ({
    reference: { type: "topic" as const, id: target.id },
    title: target.title,
    target,
    unreadCount: target.unreadCount,
    savedCount: target.savedCount,
  });
  const hierarchy = [
    {
      reference: { type: "group" as const, id: "folder" },
      title: "Folder",
      unreadCount: 3,
      savedCount: 0,
      children: [leaf(zulu), leaf(alpha)],
    },
  ];
  const render = (filter: string) =>
    act(async () =>
      root.render(
        <FavoriteList
          favorites={favorites}
          hierarchy={hierarchy}
          filter={filter}
          onClickHeader={vi.fn()}
        />
      )
    );
  const header = () =>
    (container.firstElementChild as HTMLElement).dataset.count;
  await render("");
  expect(header()).toBe("2");
  await render("zu");
  expect(header()).toBe("1");
  // A matching folder name admits everything inside it.
  await render("folder");
  expect(header()).toBe("2");
  // The count keeps what the text does not name.
  mocks.countKind = "unread";
  await render("nothing");
  expect(header()).toBe("2");
});
