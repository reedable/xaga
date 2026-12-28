// What the user sees for the titles, Feed names, Feed descriptions and author names in
// saved files. Saved values enter through the native boundary, so these tests do not
// depend on where the app sanitizes them.
import { act, useEffect, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  results: {} as Record<string, unknown>,
  invoke: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    label: "main",
    onCloseRequested: async () => () => {},
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("react-virtuoso", () => import("./test/mockVirtuoso"));
vi.mock("@reedable/lliwio-css/index.css?inline", () => ({ default: "" }));

const app = vi.hoisted(() => ({
  articles: {
    findArticleByUrl: vi.fn(),
    loadArticle: async () => undefined,
    saveExtractedArticle: async () => undefined,
    readEntry: vi.fn(),
  },
  html: "",
  authors: [] as string[],
  noop: () => {},
  sink: { pushError: vi.fn() },
  events: {
    setFindEnabled: () => {},
    onUnreadChanged: () => () => {},
    onBookmarkChanged: () => () => {},
    onLoaderClosed: () => () => {},
  },
  appearance: {
    htmlReaderView: "reader",
    themeMode: "light",
    xagaColors: true,
    htmlReaderFontFamily: "system",
    htmlReaderFontSize: 16,
    htmlReaderLineHeight: 1.75,
  },
}));
vi.mock("./hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("./hooks/useErrorSink", () => ({ useErrorSink: () => app.sink }));
vi.mock("./hooks/useFeeds", () => ({
  useFeeds: () => ({ loadingFeedIds: new Set<string>() }),
}));
vi.mock("./hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: null }),
}));
vi.mock("./hooks/useAppearance", () => ({
  useAppearance: () => app.appearance,
}));
vi.mock("./hooks/useEvents", () => ({ useEvents: () => app.events }));
vi.mock("./hooks/useAnnotations", () => ({
  useAnnotations: () => ({
    annotations: [],
    setAnnotationsFromArticle: app.noop,
  }),
}));
vi.mock("./hooks/useArticles", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./hooks/useArticles")>()),
  useArticles: () => app.articles,
}));
vi.mock("./utils/ArticleLoadAttempt", () => ({
  default: {
    create: async () => ({
      runStep: async (_: string, step: () => unknown) => step(),
      complete: async () => {},
    }),
  },
}));
vi.mock("./components/content/RelatedEntityList", () => ({
  RelatedEntityList: () => null,
}));
vi.mock("./components/content/HtmlReader", () => ({
  HtmlReader: ({ html, authors }: { html: string; authors: string[] }) => {
    useEffect(() => {
      app.html = html;
      app.authors = authors;
    }, [html, authors]);
    return null;
  },
}));

import ArticleReader from "./components/content/ArticleReader";
import EditFeedDialog from "./components/dialogs/EditFeedDialog";
import { EntityListRow } from "./components/list/EntityListRow";
import FeedList from "./components/sidebar/FeedList";
import type { Feed } from "./domain";
import { PlatformContext } from "./platform/Platform";
import { TauriPlatform } from "./platform/TauriPlatform";
import { CollectionProviders } from "./test/CollectionProviders";
import { MemoryRouter } from "./test/NavigationRouter";
import { authorCredit } from "./text/buildEntryHtml";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const times = {
  createdAt: "2026-01-01T00:00:00Z",
  updatedAt: null,
};
const FEED = {
  ...times,
  id: "feed",
  title: "Feed",
  url: "https://example.com/feed",
  articleView: null,
  summary: null,
  entryCount: 0,
  unreadCount: 0,
  savedCount: 0,
  isFavorite: false,
  members: [],
};
const LISTED = {
  id: "entry",
  title: "Entry",
  url: "https://example.com/",
  createdAt: times.createdAt,
  effectiveAt: times.createdAt,
  color: null,
  isFavorite: false,
  isSaved: false,
  isUnread: true,
  tagIds: [],
};
const ARTICLE = {
  ...times,
  id: "entry",
  title: "Entry",
  url: "https://example.com/",
  effectiveAt: times.createdAt,
  publishedAt: null,
  color: null,
  comment: null,
  favicon: null,
  isFavorite: false,
  isSaved: false,
  isTrashed: false,
  isUnread: true,
  annotations: [],
};

const signal = new AbortController().signal;
const ATTACK = "<img src=x onerror=steal()><script>steal()</script>";
let platform: TauriPlatform;
let root: ReturnType<typeof createRoot> | undefined;
let container: HTMLDivElement;

beforeEach(() => {
  native.results = {};
  native.invoke.mockReset();
  native.invoke.mockImplementation(async (command: string) => {
    if (command in native.results) return native.results[command];
    throw new Error(`Unexpected native command: ${command}`);
  });
  app.html = "";
  app.authors = [];
  platform = new TauriPlatform();
  container = document.createElement("div");
  document.body.append(container);
});
afterEach(async () => {
  await act(async () => root?.unmount());
  root = undefined;
  container.remove();
});

async function render(children: ReactNode, feeds: Feed[] = [], state = {}) {
  root = createRoot(container);
  await act(async () =>
    root!.render(
      <PlatformContext.Provider value={platform}>
        <MemoryRouter initialEntries={[{ pathname: "/", state }]}>
          <CollectionProviders lists={{ feeds, topics: [], sites: [] }}>
            {children}
          </CollectionProviders>
        </MemoryRouter>
      </PlatformContext.Provider>
    )
  );
}

async function readFeed(saved: { title: string; summary?: string }) {
  native.results.list_feeds = [{ ...FEED, ...saved }];
  return (await platform.listFeeds(signal))[0];
}

function expectNoMarkup(element: ParentNode) {
  expect(element.querySelector("canvas, local, curious, script")).toBeNull();
  expect(element.querySelector("[onerror], [src=x]")).toBeNull();
}

it.each([
  ["News &lt;local&gt;", "News <local>"],
  [`News &lt;local&gt;${ATTACK}`, "News <local>"],
  ["AT&amp;T", "AT&T"],
])("the sidebar shows the saved Feed name %s as %s", async (saved, shown) => {
  const feed = await readFeed({ title: saved });
  await render(
    <FeedList
      isExpanded
      feeds={[feed]}
      onEditFeed={vi.fn()}
      onClickHeader={vi.fn()}
    />,
    [feed]
  );
  const names = Array.from(container.querySelectorAll("*"))
    .filter((element) => !element.children.length)
    .map((element) => element.textContent);
  expect(names).toContain(shown);
  expect(container.textContent).not.toContain("&lt;");
  expect(container.textContent).not.toContain("steal");
  expectNoMarkup(container);
});

it.each([
  ["Using the &lt;canvas&gt; element", "Using the <canvas> element"],
  [`Drawing with &lt;canvas&gt;${ATTACK}`, "Drawing with <canvas>"],
])("the list shows the saved title %s as %s", async (saved, shown) => {
  native.results.list_all_entities = [{ ...LISTED, title: saved }];
  const [entity] = await platform.listAllEntities(signal, "all");
  await render(
    <EntityListRow
      entity={entity as never}
      selected={false}
      tabIndex={0}
      rowRef={null}
      onKeyDown={vi.fn()}
      onClick={vi.fn()}
    />
  );
  expect(container.textContent).toContain(shown);
  expect(container.textContent).not.toContain("steal");
  expectNoMarkup(container);
});

it("the list shows an annotation exactly as the user marked it", async () => {
  const text = "the <canvas> & &lt;video&gt; elements";
  const saved = "the &lt;canvas&gt; &amp; &amp;lt;video&amp;gt; elements";
  native.results.list_all_entities = [
    {
      ...LISTED,
      id: "annotation",
      reference: "entry",
      color: "blue",
      title: saved,
    },
  ];
  const [entity] = await platform.listAllEntities(signal, "all");
  await render(
    <EntityListRow
      entity={entity as never}
      selected={false}
      tabIndex={0}
      rowRef={null}
      onKeyDown={vi.fn()}
      onClick={vi.fn()}
    />
  );
  expect(container.textContent).toContain(text);
});

async function openEditFeed(feed: Feed) {
  native.results.update_feed_settings = FEED;
  await render(
    <EditFeedDialog
      open
      feed={feed}
      onClose={vi.fn()}
      onAdd={vi.fn()}
      onUpdateSettings={(id, title, articleView) =>
        platform.updateFeedSettings(signal, id, title, articleView)
      }
      onSaved={async () => {}}
      onDelete={vi.fn()}
    />
  );
  return document.querySelector<HTMLInputElement>("input[required]")!;
}

async function submit() {
  await act(async () => {
    document
      .querySelector("form")!
      .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  });
}

const savedNames = () =>
  native.invoke.mock.calls
    .filter(([command]) => command === "update_feed_settings")
    .map(([, args]) => (args as { title: string }).title);

it("Edit Feed shows the name and description as text and saves no unchanged name", async () => {
  const feed = await readFeed({
    title: "News &lt;local&gt;",
    summary: "Q&amp;A for &lt;curious&gt; readers Weekly",
  });
  const name = await openEditFeed(feed);
  expect(name.value).toBe("News <local>");
  expect(document.body.textContent).toContain(
    "Q&A for <curious> readers Weekly"
  );
  expectNoMarkup(document);
  await submit();
  expect(savedNames()).toEqual([]);
});

it("Edit Feed never shows a script in a saved name or description as markup", async () => {
  const name = await openEditFeed(
    await readFeed({
      title: `News${ATTACK}`,
      summary: `Weekly &lt;news&gt;${ATTACK}`,
    })
  );
  expect(name.value).toBe("News");
  expect(document.body.textContent).toContain("Weekly <news>");
  expect(document.body.textContent).not.toContain("steal");
  expectNoMarkup(document);
});

it("Edit Feed sends a changed name as the user typed it", async () => {
  const name = await openEditFeed(
    await readFeed({ title: "News &lt;local&gt;" })
  );
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(name, "News <regional> & more");
    name.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await submit();
  expect(savedNames()).toEqual(["News <regional> & more"]);
});

it("the reader shows the title and authors as text and strips the summary", async () => {
  native.results.read_article = {
    ...ARTICLE,
    title: `Drawing with &lt;canvas&gt;${ATTACK}`,
    summary: `<p>Learn <b>shapes</b></p>${ATTACK}`,
    content: `<p>Learn <b>shapes</b></p>${ATTACK}`,
  };
  native.results.read_article_authors = [`Smith &amp; Sons${ATTACK}`];
  native.results.get_load_remote_image = false;
  native.results.read_entry_images = [null];
  app.articles.findArticleByUrl.mockResolvedValue(
    await platform.readArticle(signal, "entry")
  );
  await render(<ArticleReader htmlReaderView="reader" />, [], {
    url: "https://example.com/",
    entryId: "entry",
  });
  await vi.waitFor(() => expect(app.authors).toHaveLength(1));

  const reader = new DOMParser().parseFromString(app.html, "text/html");
  expect(reader.querySelector("h1")?.textContent).toBe("Drawing with <canvas>");
  expect(reader.querySelector("article b")?.textContent).toBe("shapes");
  expect(reader.querySelector("[onerror]")).toBeNull();
  expect(reader.querySelector("article script")).toBeNull();
  expect(reader.querySelector("header script, header img")).toBeNull();
  expect(authorCredit(app.authors)).toBe("By Smith & Sons");
});
