import { act, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CollectionFilter } from "../../collectionFilter";
import type { CollectionFilterContextValue } from "../../providers/CollectionFilterContext";
import { Sidebar } from "./Sidebar";

const mocks = vi.hoisted(() => ({
  readOnly: false,
  embeddingState: "ready",
  collectionFilter: {
    filter: "all",
    countKind: null,
    countAll: true,
    setFilter: vi.fn(),
    libraryFilter: { tagIds: [], text: "" },
    libraryFiltering: false,
    setLibraryFilter: () => {},
  } as CollectionFilterContextValue,
  selectShortcutTarget: vi.fn(),
  allCounts: { entryCount: 5, unreadCount: 2, savedCount: 4 } as {
    entryCount: number;
    unreadCount: number;
    savedCount: number;
  } | null,
  state: {} as { shortcutId?: string; articleScopeId?: string },
  loadingFeedIds: new Set<string>(),
  feeds: [
    {
      id: "feed-alpha",
      title: "Alpha Feed",
      unreadCount: 1,
      savedCount: 0,
      matchCount: 0,
    },
    {
      id: "feed-beta",
      title: "Beta Feed",
      unreadCount: 1,
      savedCount: 2,
      matchCount: 0,
    },
    {
      id: "feed-gamma",
      title: "Gamma Feed",
      unreadCount: 0,
      savedCount: 1,
      matchCount: 0,
    },
  ],
  sites: [
    {
      id: "site-alpha",
      title: "Alpha Site",
      unreadCount: 1,
      savedCount: 0,
      matchCount: 0,
    },
    {
      id: "site-beta",
      title: "Beta Site",
      unreadCount: 1,
      savedCount: 2,
      matchCount: 0,
    },
    {
      id: "site-gamma",
      title: "Gamma Site",
      unreadCount: 0,
      savedCount: 1,
      matchCount: 0,
    },
  ],
  topics: [
    {
      id: "topic-alpha",
      title: "Alpha Topic",
      unreadCount: 1,
      savedCount: 0,
      matchCount: 0,
    },
    {
      id: "topic-beta",
      title: "Beta Topic",
      unreadCount: 1,
      savedCount: 2,
      matchCount: 0,
    },
    {
      id: "topic-gamma",
      title: "Gamma Topic",
      unreadCount: 0,
      savedCount: 1,
      matchCount: 0,
    },
  ],
}));

vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => mocks.collectionFilter,
}));
vi.mock("../../providers/TagsContext", () => ({
  useTags: () => ({ tags: [], hasLoaded: true, unreadCount: 0 }),
}));
vi.mock("./TagList", () => ({
  default: () => <div data-section="tags" data-titles="" />,
}));
vi.mock("../../hooks/useAbortController", () => ({
  default: () => [undefined, { current: new AbortController() }],
}));
vi.mock("../../hooks/usePinnedEntries", () => ({ usePinnedEntries: () => [] }));
vi.mock("../../hooks/useShortcutTargets", () => ({
  useShortcutTargets: () => ({
    targets: [...mocks.feeds, ...mocks.topics],
    missing: [],
  }),
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.embeddingState,
}));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
const appearance = vi.hoisted(() => ({
  showSidebar: true,
  setShowSidebar: vi.fn(),
}));
vi.mock("../../hooks/useAppearance", () => ({
  useAppearance: () => appearance,
}));
vi.mock("../../hooks/useSidebar", () => ({
  useSidebar: () => ({ expandedList: null, setExpandedList: vi.fn() }),
}));
vi.mock("../../hooks/useTopics", () => ({
  useTopics: () => ({
    topics: mocks.topics,
    pinnedTopicIds: ["topic-alpha", "topic-beta"],
  }),
}));
vi.mock("../../hooks/useFeeds", () => ({
  useFeeds: () => ({
    loading: false,
    loadingFeedIds: mocks.loadingFeedIds,
    feeds: mocks.feeds,
    pinnedFeedIds: ["feed-alpha", "feed-beta"],
    refreshAllFeeds: vi.fn(),
  }),
}));
vi.mock("../../hooks/useSites", () => ({
  useSites: () => ({ sites: mocks.sites }),
}));

vi.mock("../../hooks/useRouter", () => ({
  default: () => ({
    state: mocks.state,
    selectShortcutTarget: mocks.selectShortcutTarget,
  }),
}));
vi.mock("../../hooks/useAllEntitiesCounts", () => ({
  useAllEntitiesCounts: () => mocks.allCounts,
}));

function listMock(section: string) {
  return ({
    children,
    ...props
  }: {
    children?: ReactNode;
    [key: string]: unknown;
  }) => {
    const collections =
      (props.shortcuts as typeof mocks.topics | undefined) ??
      (props.topics as typeof mocks.topics | undefined) ??
      (props.feeds as typeof mocks.feeds | undefined) ??
      (props.sites as typeof mocks.sites | undefined) ??
      [];
    return (
      <div
        data-section={section}
        data-filter={
          section === "shortcuts" ? String(props.filter ?? "") : undefined
        }
        data-titles={collections
          .filter(
            ({ title }) =>
              section !== "shortcuts" ||
              title.toLocaleLowerCase().includes(
                String(props.filter ?? "")
                  .trim()
                  .toLocaleLowerCase()
              )
          )
          .map(({ title }) => title)
          .join(",")}
      >
        {children}
      </div>
    );
  };
}

vi.mock("./ShortcutList", () => ({ default: listMock("shortcuts") }));
vi.mock("./TopicList", () => ({ default: listMock("topics") }));
vi.mock("./FeedList", () => ({ default: listMock("feeds") }));
vi.mock("./SiteList", () => ({ default: listMock("sites") }));
vi.mock("./HistoryList", () => ({
  default: () => <div data-section="history" />,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;

/** Only the Beta collections hold items that match the library filter. */
function setMatchCounts(beta: number) {
  for (const collection of [...mocks.feeds, ...mocks.sites, ...mocks.topics])
    collection.matchCount = collection.id.endsWith("beta") ? beta : 0;
}

function selectFilter(filter: CollectionFilter, text = "") {
  const libraryFiltering = !!text.trim();
  mocks.collectionFilter = {
    filter,
    countKind: libraryFiltering ? "match" : filter === "all" ? null : filter,
    countAll: filter === "all" && !libraryFiltering,
    setFilter: vi.fn(),
    libraryFilter: { tagIds: [], text },
    libraryFiltering,
    setLibraryFilter: () => {},
  };
}

beforeEach(() => {
  mocks.embeddingState = "ready";
  selectFilter("all");
  setMatchCounts(2);
  mocks.allCounts = { entryCount: 5, unreadCount: 2, savedCount: 4 };
  mocks.state = {};
  mocks.loadingFeedIds = new Set();
  vi.clearAllMocks();
  container = document.createElement("div");
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
});

it("also keeps collections whose names contain the trimmed, case-insensitive library text", async () => {
  selectFilter("all", "  ALPHA  ");
  await act(async () => {
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={false}
        onFilterPanelOpenChange={vi.fn()}
      />
    );
  });

  expect(
    container
      .querySelector('[data-section="shortcuts"]')
      ?.getAttribute("data-titles")
  ).toBe("Alpha Feed,Alpha Topic");
  expect(
    container
      .querySelector('[data-section="topics"]')
      ?.getAttribute("data-titles")
  ).toBe("Alpha Topic,Beta Topic");
  expect(
    container
      .querySelector('[data-section="feeds"]')
      ?.getAttribute("data-titles")
  ).toBe("Alpha Feed,Beta Feed");
  expect(
    container
      .querySelector('[data-section="sites"]')
      ?.getAttribute("data-titles")
  ).toBe("Alpha Site,Beta Site");
});

it("keeps All items and every section available with zero matches", async () => {
  setMatchCounts(0);
  selectFilter("unread", "missing");
  await act(async () => {
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={false}
        onFilterPanelOpenChange={vi.fn()}
      />
    );
  });

  expect(container.querySelectorAll("[data-section]")).toHaveLength(5);
  expect(
    [...container.querySelectorAll("[data-section]")].every(
      (section) => section.getAttribute("data-titles") === ""
    )
  ).toBe(true);

  expect(container.querySelector('input[name="library-filter"]')).toBeNull();
  const allItems = [
    ...container.querySelectorAll<HTMLElement>('[role="button"]'),
  ].filter((button) => button.getAttribute("data-testid") === "all-items");
  expect(allItems).toHaveLength(1);
  expect(
    allItems[0]
      .parentElement!.querySelector("[data-collection-count]")
      ?.getAttribute("data-collection-count")
  ).toBeUndefined();
  await act(async () => allItems[0].click());
  expect(mocks.selectShortcutTarget).toHaveBeenCalledWith(
    expect.objectContaining({ title: "All items", unreadCount: 2 })
  );
  const firstSection = container.querySelector("[data-section]");
  expect(firstSection).not.toBeNull();
  expect(
    allItems[0].compareDocumentPosition(firstSection!) &
      Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
});

vi.mock("../../hooks/useMissingPins", () => ({ useMissingPins: () => [] }));

it("preserves All items selection and shows no per-row progress while feeds load", async () => {
  const { ALL_ENTITIES } = await import("../../Shortcuts");
  mocks.state = { shortcutId: ALL_ENTITIES.id };
  mocks.loadingFeedIds = new Set(["feed-alpha"]);
  const render = () =>
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={false}
        onFilterPanelOpenChange={vi.fn()}
      />
    );
  await act(async () => render());
  const item = container.querySelector("li")!;
  expect(
    item.querySelector('[role="button"]')!.classList.contains("Mui-selected")
  ).toBe(true);
  expect(item.querySelector('[role="progressbar"]')).toBeNull();
  mocks.state = { shortcutId: ALL_ENTITIES.id, articleScopeId: "article" };
  mocks.loadingFeedIds = new Set();
  await act(async () => render());
  expect(
    item.querySelector('[role="button"]')!.classList.contains("Mui-selected")
  ).toBe(false);
  expect(item.querySelector('[role="progressbar"]')).toBeNull();
});

it("keeps the filter control available in a read-only library", async () => {
  mocks.readOnly = true;
  await act(async () =>
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={false}
        onFilterPanelOpenChange={vi.fn()}
      />
    )
  );
  expect(
    container.querySelector<HTMLButtonElement>(
      '[data-testid="sidebar-filter-trigger"]'
    )?.disabled
  ).toBe(false);
  expect(
    container.querySelector<HTMLButtonElement>('button[data-testid="refresh"]')
      ?.disabled
  ).toBe(true);
  mocks.readOnly = false;
});

it.each([
  { filter: "all", text: "", expected: ["Alpha", "Beta", "Gamma"] },
  { filter: "unread", text: "", expected: ["Alpha", "Beta"] },
  { filter: "saved", text: "", expected: ["Beta", "Gamma"] },
  // Names match whatever the choice, and the items they hold do not matter.
  { filter: "saved", text: "alpha", expected: ["Alpha", "Beta"] },
  { filter: "unread", text: "gamma", expected: ["Beta", "Gamma"] },
  { filter: "all", text: "no such name", expected: ["Beta"] },
] as const)(
  "shows collections that pass filter=$filter text=$text",
  async ({ filter, text, expected }) => {
    selectFilter(filter, text);
    await act(async () =>
      root.render(
        <Sidebar
          onAddFeed={vi.fn()}
          onAddTopic={vi.fn()}
          onEditFeed={vi.fn()}
          onEditTopic={vi.fn()}
          onEditSite={vi.fn()}
          filterPanelOpen={false}
          onFilterPanelOpenChange={vi.fn()}
        />
      )
    );
    for (const [section, kind] of [
      ["topics", "Topic"],
      ["feeds", "Feed"],
      ["sites", "Site"],
    ])
      expect(
        container
          .querySelector(`[data-section="${section}"]`)
          ?.getAttribute("data-titles")
      ).toBe(expected.map((name) => `${name} ${kind}`).join(","));
    expect(
      container
        .querySelector('[data-testid="all-items"]')!
        .parentElement!.querySelector("[data-collection-count]")
        ?.getAttribute("data-collection-count")
    ).toBe(text ? undefined : { all: "5", unread: "2", saved: "4" }[filter]);
    expect(
      container
        .querySelector('[data-testid="sidebar-filter-trigger"] .MuiBadge-badge')
        ?.classList.contains("MuiBadge-invisible")
    ).toBe(filter === "all" && !text);
  }
);

it.each([
  { panelOpen: false, dotHidden: false },
  { panelOpen: true, dotHidden: true },
])(
  "hides the active-filter dot only while the panel is open (panelOpen=$panelOpen)",
  async ({ panelOpen, dotHidden }) => {
    selectFilter("unread", "");
    await act(async () =>
      root.render(
        <Sidebar
          onAddFeed={vi.fn()}
          onAddTopic={vi.fn()}
          onEditFeed={vi.fn()}
          onEditTopic={vi.fn()}
          onEditSite={vi.fn()}
          filterPanelOpen={panelOpen}
          onFilterPanelOpenChange={vi.fn()}
        />
      )
    );
    const trigger = container.querySelector(
      '[data-testid="sidebar-filter-trigger"]'
    )!;
    expect(
      trigger
        .querySelector(".MuiBadge-badge")
        ?.classList.contains("MuiBadge-invisible")
    ).toBe(dotHidden);
    expect(trigger.getAttribute("aria-label")).toContain("filter active");
  }
);

it("moves focus into the panel from the button and back on Escape", async () => {
  function Host() {
    const [open, setOpen] = useState(false);
    return (
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={open}
        onFilterPanelOpenChange={setOpen}
      />
    );
  }
  document.body.append(container);
  await act(async () => root.render(<Host />));
  const trigger = container.querySelector<HTMLElement>(
    '[data-testid="sidebar-filter-trigger"]'
  )!;
  const input = () =>
    container.querySelector<HTMLInputElement>('input[name="library-filter"]');
  expect(trigger.getAttribute("aria-expanded")).toBe("false");
  await act(async () => trigger.click());
  expect(trigger.getAttribute("aria-expanded")).toBe("true");
  expect(document.activeElement).toBe(input());
  await act(async () => {
    input()!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
    );
  });
  expect(input()).toBeNull();
  expect(document.activeElement).toBe(trigger);
  container.remove();
});

it("does not take focus when the panel starts open", async () => {
  document.body.append(container);
  await act(async () =>
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen
        onFilterPanelOpenChange={vi.fn()}
      />
    )
  );
  expect(
    container.querySelector('input[name="library-filter"]')
  ).not.toBeNull();
  expect(document.activeElement).toBe(document.body);
  container.remove();
});

async function renderSidebar() {
  await act(async () => {
    root.render(
      <Sidebar
        onAddFeed={vi.fn()}
        onAddTopic={vi.fn()}
        onEditFeed={vi.fn()}
        onEditTopic={vi.fn()}
        onEditSite={vi.fn()}
        filterPanelOpen={false}
        onFilterPanelOpenChange={vi.fn()}
      />
    );
  });
  return container.querySelector('[data-testid="all-items"]')!.parentElement!;
}

it("shows zero beside All items under All for an empty library", async () => {
  mocks.allCounts = { entryCount: 0, unreadCount: 0, savedCount: 0 };
  const row = await renderSidebar();
  expect(row.querySelector("[data-collection-count]")?.textContent).toBe("0");
});

it("leaves the All items count empty while counts are unavailable", async () => {
  mocks.allCounts = null;
  const row = await renderSidebar();
  expect(row.querySelector("[data-collection-count]")).toBeNull();
});

it("keeps the All items row a focusable button beside its count", async () => {
  const row = await renderSidebar();
  const button = row.querySelector<HTMLElement>('[data-testid="all-items"]')!;
  expect(button.getAttribute("role")).toBe("button");
  expect(button.tabIndex).toBe(0);
  expect(button.textContent).toBe("All items");
  expect(row.querySelector("[data-collection-count]")?.textContent).toBe("5");
});

it("lists History after Tags, and after Feeds when indexing is off", async () => {
  const render = async (indexing: boolean) => {
    mocks.embeddingState = indexing ? "ready" : "disabled";
    await act(async () => {
      root.render(
        <Sidebar
          historyYears={[2025]}
          onAddFeed={vi.fn()}
          onAddTopic={vi.fn()}
          onEditFeed={vi.fn()}
          onEditTopic={vi.fn()}
          onEditSite={vi.fn()}
          filterPanelOpen={false}
          onFilterPanelOpenChange={vi.fn()}
        />
      );
    });
    return [...container.querySelectorAll("[data-section]")].map((section) =>
      section.getAttribute("data-section")
    );
  };

  expect(await render(true)).toEqual([
    "shortcuts",
    "topics",
    "feeds",
    "sites",
    "tags",
    "history",
  ]);
  expect(await render(false)).toEqual(["feeds", "history"]);
});

it("orders the button group Refresh, Filter, Sidebar toggle and hides the Sidebar", async () => {
  appearance.showSidebar = true;
  appearance.setShowSidebar.mockClear();
  await renderSidebar();
  const toggle = container.querySelector<HTMLButtonElement>(
    '[data-testid="sidebar-toggle"]'
  )!;
  const refresh = container.querySelector('[data-testid="refresh"]')!;
  expect(toggle.getAttribute("aria-pressed")).toBe("true");
  expect(toggle.title).toBe("Show Sidebar");
  expect(toggle.parentElement).toBe(refresh.closest("span")!.parentElement);
  const filter = container.querySelector(
    '[data-testid="sidebar-filter-trigger"]'
  )!;
  expect(refresh.closest("span")!.nextElementSibling).toBe(filter);
  expect(filter.nextElementSibling).toBe(toggle);
  await act(async () => toggle.click());
  expect(appearance.setShowSidebar).toHaveBeenCalledWith(false);
});
