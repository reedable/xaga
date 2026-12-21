import { act } from "react";
import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Topic } from "../../types";
import ShortcutList from "./ShortcutList";

const mocks = vi.hoisted(() => ({
  countKind: null as "unread" | null,
  selectShortcutTarget: vi.fn(),
  state: {} as { articleScopeId?: string; siteHostname?: string },
}));

vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("./ShortcutTree", () => ({
  default: ({
    nodes,
    renderTarget,
  }: {
    nodes: import("../../utils/projectPinTree").ShortcutNode[];
    renderTarget: (
      node: import("../../utils/projectPinTree").ShortcutNode
    ) => ReactNode;
  }) => <>{nodes.map(renderTarget)}</>,
}));
vi.mock("../../hooks/useAbortController", () => ({
  default: () => [undefined, { current: new AbortController() }],
}));
vi.mock("../../hooks/useFeeds", () => ({
  useFeeds: () => ({ loadingFeedIds: new Set<string>() }),
}));
vi.mock("../../hooks/useRouter", () => ({
  default: () => ({
    selectShortcutTarget: mocks.selectShortcutTarget,
    state: mocks.state,
  }),
}));
vi.mock("../../hooks/useAllEntitiesCounts", () => ({
  useAllEntitiesCounts: () => undefined,
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: mocks.countKind }),
}));
vi.mock("./ExpandableList", () => ({
  default: ({
    children,
    count,
    total,
  }: {
    children: ReactNode;
    count: number;
    total?: number;
  }) => (
    <div data-count={count} data-total={total}>
      {children}
    </div>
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

const shortcuts: Topic[] = [
  {
    __kind: "topic",
    members: [],
    isPinned: true,
    id: "zulu",
    title: "Zulu",
    createdAt: "2026-01-01T00:00:00Z",
    entryCount: 1,
    unreadCount: 2,
    savedCount: 0,
  },
  {
    __kind: "topic",
    members: [],
    isPinned: true,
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
  vi.clearAllMocks();
  container = document.createElement("div");
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
});

it("renders pinned collections in name order", async () => {
  await act(async () => {
    root.render(
      <ShortcutList isExpanded shortcuts={shortcuts} onClickHeader={vi.fn()} />
    );
  });

  expect(
    [...container.firstElementChild!.children].map((element) =>
      element.getAttribute("data-collection-title")
    )
  ).toEqual(["Alpha", "Zulu"]);
});

it("sorts article shortcuts at zero, displays no count, and selects their article scope", async () => {
  mocks.countKind = "unread";
  mocks.state = { articleScopeId: "article" };
  const article = {
    __kind: "entry" as const,
    id: "article",
    title: "Article",
    url: "https://example.org",
    createdAt: "2026-10-29",

    isUnread: true,
    isPinned: true,
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
  };
  await act(async () =>
    root.render(
      <ShortcutList
        isExpanded
        shortcuts={[...shortcuts, article]}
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
  expect(mocks.selectShortcutTarget).toHaveBeenCalledWith(article);
});

it("sorts pinned Sites with other shortcuts and selects Site scope", async () => {
  const site = {
    id: "example.com",
    __kind: "site" as const,
    title: "example.com",
    entryCount: 8,
    unreadCount: 5,
    savedCount: 0,
  };
  mocks.countKind = "unread";
  mocks.state = { siteHostname: site.id };
  await act(async () =>
    root.render(
      <ShortcutList
        isExpanded
        shortcuts={[...shortcuts, site]}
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
  expect(mocks.selectShortcutTarget).toHaveBeenCalledWith(site);
});

it("counts matching shortcuts at every depth, without folders", async () => {
  const [zulu, alpha] = shortcuts;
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
        <ShortcutList
          shortcuts={shortcuts}
          hierarchy={hierarchy}
          filter={filter}
          onClickHeader={vi.fn()}
        />
      )
    );
  const header = () => {
    const { count, total } = (container.firstElementChild as HTMLElement)
      .dataset;
    return [count, total];
  };
  await render("");
  expect(header()).toEqual(["2", undefined]);
  await render("zu");
  expect(header()).toEqual(["1", "2"]);
  // A matching folder name admits everything inside it.
  await render("folder");
  expect(header()).toEqual(["2", "2"]);
  // The count keeps what the text does not name.
  mocks.countKind = "unread";
  await render("nothing");
  expect(header()).toEqual(["2", "2"]);
});
