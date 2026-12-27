import { act, createRef, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { LoaderClosed } from "../../platform/Platform";
import ArticleReader, { type ArticleReaderHandle } from "./ArticleReader";

// This test follows summary data through React; stylesheet bundling is checked
// by the application build and rendering by the native WebKit probe.
vi.mock("@reedable/lliwio-css/index.css?inline", () => ({ default: "" }));

const mocks = vi.hoisted(() => ({
  appearance: {
    htmlReaderView: "summary" as "summary" | "reader",
    themeMode: "light",
    xagaColors: true,
    htmlReaderFontFamily: "system",
    htmlReaderFontSize: 16,
    htmlReaderLineHeight: 1.75,
  },
  article: {
    id: "entry",
    title: "Comic",
    summary: '<img src="https://example.org/comic.png" alt="Comic">',
    content: "Full body",
  } as {
    id: string;
    title: string;
    summary?: string;
    content: string;
    publishedAt?: string;
  },
  html: "",
  authors: [] as string[],
  sink: { pushError: vi.fn() },
  platform: {
    getLoadRemoteImage: vi.fn().mockResolvedValue(false),
    readArticleAuthors: vi.fn(),
    readEntryImages: vi.fn(),
    recoverEntryImages: vi.fn(),
  },
  noop: () => {},
  events: {
    setFindEnabled: vi.fn(),
    onUnreadChanged: () => () => {},
    onBookmarkChanged: () => () => {},
    onLoaderClosed: vi.fn((callback: (event: LoaderClosed) => void) => {
      void callback;
      return () => {};
    }),
  },
  router: {
    state: { url: "https://example.org/comic", entryId: "entry" },
    selectUrl: () => {},
    replaceUrl: () => {},
  },
  find: vi.fn(),
  load: vi.fn(),
  save: vi.fn(),
  read: vi.fn(),
}));
vi.mock("../../hooks/useAppearance", () => ({
  useAppearance: () => mocks.appearance,
}));
vi.mock("../../hooks/useRouter", () => ({ default: () => mocks.router }));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => mocks.platform,
}));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../../hooks/useEvents", () => ({ useEvents: () => mocks.events }));
vi.mock("../../hooks/useArticles", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../hooks/useArticles")>()),
  useArticles: () => ({
    findArticleByUrl: mocks.find,
    loadArticle: mocks.load,
    saveExtractedArticle: mocks.save,
    readEntry: mocks.read,
  }),
}));
vi.mock("../../hooks/useAnnotations", () => ({
  useAnnotations: () => ({
    annotations: [],
    setAnnotationsFromArticle: mocks.noop,
  }),
}));
vi.mock("../../utils/ArticleLoadAttempt", () => ({
  default: {
    create: async () => ({
      runStep: async (_: string, fn: () => unknown) => fn(),
      complete: async () => {},
    }),
  },
}));
vi.mock("./RelatedEntityList", () => ({ RelatedEntityList: () => null }));
vi.mock("./HtmlReader", () => ({
  HtmlReader: ({ html, authors }: { html: string; authors: string[] }) => {
    useEffect(() => {
      mocks.html = html;
      mocks.authors = authors;
    }, [html, authors]);
    return null;
  },
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
beforeEach(() => {
  vi.clearAllMocks();
  mocks.html = "";
  mocks.platform.getLoadRemoteImage.mockResolvedValue(false);
  mocks.platform.readEntryImages.mockResolvedValue([null]);
  mocks.platform.readArticleAuthors.mockResolvedValue([]);
  mocks.article.publishedAt = undefined;
  mocks.appearance.htmlReaderView = "summary";
  mocks.article.summary =
    '<img src="https://example.org/comic.png" alt="Comic">';
  mocks.find.mockImplementation(async () => mocks.article);
  container = document.createElement("div");
  root = createRoot(container);
});
afterEach(async () => {
  await act(() => root.unmount());
});

function expectReaderTitle(title: string) {
  const readerDocument = new DOMParser().parseFromString(
    mocks.html,
    "text/html"
  );
  expect(
    readerDocument.querySelector("body > header > .xaga-reader-heading > h1")
      ?.textContent
  ).toBe(title);
}

it("presents unavailable summary image text consistently across view switches", async () => {
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expectReaderTitle("Comic");
  expect(mocks.html).toContain('class="xaga-unavailable-image">Comic</span>');
  expect(mocks.html).not.toContain('src="https://');
  mocks.appearance.htmlReaderView = "reader";
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  const readerDocument = new DOMParser().parseFromString(
    mocks.html,
    "text/html"
  );
  expect(readerDocument.querySelector("article")?.textContent).toBe(
    "Full body"
  );
  mocks.appearance.htmlReaderView = "summary";
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expectReaderTitle("Comic");
  expect(mocks.html).toContain('class="xaga-unavailable-image">Comic</span>');
  expect(mocks.html).not.toContain('src="https://');
  expect(mocks.sink.pushError).not.toHaveBeenCalled();
});

it("has no external title heading outside the iframe document", async () => {
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expect(document.querySelector("h1")).toBeNull();
  expectReaderTitle("Comic");
});

it("does not invent a remote URL to repair a missing hash-only local image", async () => {
  mocks.article.summary = "![Missing image](../images/entry/0123456789ab)";
  mocks.platform.getLoadRemoteImage.mockResolvedValue(true);
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expect(mocks.platform.readEntryImages).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    "entry",
    ["../images/entry/0123456789ab"]
  );
  expect(mocks.html).toContain("Missing image");
  expect(mocks.html).not.toContain('src="../images/');
  expect(mocks.platform.recoverEntryImages).not.toHaveBeenCalled();
});
it("says that an article has no summary instead of showing an empty document", async () => {
  mocks.article.summary = undefined;
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expect(mocks.find).toHaveBeenCalled();
  expect(mocks.html).toBe("");
  const message = '[data-testid="summary-empty"]';
  expect(container.querySelector(message)).not.toBeNull();
  expect(mocks.events.setFindEnabled).toHaveBeenLastCalledWith(false);
  expect(mocks.sink.pushError).not.toHaveBeenCalled();

  await act(() => root.render(<ArticleReader htmlReaderView="reader" />));
  expect(container.querySelector(message)).toBeNull();
  expect(mocks.html).toContain("Full body");
});

const extracted = {
  title: "Updated",
  markdown: "Updated body",
  favicon: null,
  imageData: {},
};
const closedArticle: LoaderClosed = {
  loaderUrl: "https://example.org/comic",
  pageUrl: "https://example.org/comic",
  samePage: true,
  captureId: "capture",
  processing: false,
  article: extracted,
  error: null,
};
const processingArticle = { ...closedArticle, processing: true, article: null };
const loaderListener = () => mocks.events.onLoaderClosed.mock.calls.at(-1)![0];
async function closeLoader() {
  const callback = loaderListener();
  await act(() => callback(processingArticle));
  await act(() => callback(closedArticle));
}
function clickDialogButton(label: string) {
  const button = [...document.querySelectorAll("[role=dialog] button")].find(
    (button) => button.getAttribute("data-testid") === label
  ) as HTMLButtonElement;
  expect(button).toBeDefined();
  button.click();
}
it("offers an update on loader close and saves only after Update", async () => {
  mocks.read.mockResolvedValue(mocks.article);
  mocks.save.mockResolvedValue({
    ...mocks.article,
    title: "Updated",
    content: "Updated body",
  });
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  await closeLoader();
  expect(document.querySelector("[role=dialog]")).not.toBeNull();
  expect(mocks.save).not.toHaveBeenCalled();
  // Updating replaces saved text, so its button is not the default.
  expect(document.querySelector("[role=dialog] [data-variant=primary]")).toBe(
    null
  );
  expect(document.activeElement?.closest("button") ?? null).toBeNull();
  await act(() => clickDialogButton("update-article"));
  expect(mocks.save).toHaveBeenCalledExactlyOnceWith(mocks.article, extracted);
  expectReaderTitle("Updated");
});
it("keeps the saved article when Keep Old is selected", async () => {
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  await closeLoader();
  await act(() => clickDialogButton("keep-article"));
  expect(mocks.save).not.toHaveBeenCalled();
});

it("ignores a completed capture after leaving and returning to the article", async () => {
  const render = () =>
    act(() =>
      root.render(
        <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
      )
    );
  await render();
  await act(() => loaderListener()(processingArticle));
  mocks.router.state.url = "https://example.org/other";
  try {
    await render();
  } finally {
    mocks.router.state.url = closedArticle.loaderUrl;
  }
  await render();
  await act(() => loaderListener()(closedArticle));
  expect(document.querySelector("[role=dialog]")).toBeNull();
});

it("reports processing failure for the current capture", async () => {
  const error = { code: "app:error", message: "fixture processing error" };
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  await act(() => loaderListener()(processingArticle));
  await act(() => loaderListener()({ ...closedArticle, article: null, error }));
  expect(mocks.sink.pushError).toHaveBeenCalledWith(error);
  expect(document.querySelector("[role=dialog]")).toBeNull();
});

it("recovers a viewed summary then displays the saved local image", async () => {
  const data = "data:image/png;base64,AAAA";
  mocks.platform.getLoadRemoteImage.mockResolvedValue(true);
  mocks.platform.readEntryImages.mockResolvedValue([data]);
  mocks.platform.recoverEntryImages.mockResolvedValue({
    ...mocks.article,
    summary: '<img src="../images/entry/123456789abc" alt="Comic">',
  });
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expect(mocks.platform.recoverEntryImages).toHaveBeenCalledOnce();
  expect(mocks.platform.recoverEntryImages.mock.calls[0][2]).toMatchObject({
    summary: true,
    expected: mocks.article.summary,
    patches: [{ url: "https://example.org/comic.png" }],
  });
  expect(mocks.html).toContain(`src="${data}"`);
  expectReaderTitle("Comic");
  expect(mocks.html).not.toContain('src="https://');
});

it("does not request recovery when the setting is disabled", async () => {
  mocks.platform.getLoadRemoteImage.mockResolvedValue(false);
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView={mocks.appearance.htmlReaderView} />
    )
  );
  expect(mocks.platform.recoverEntryImages).not.toHaveBeenCalled();
  expect(mocks.html).toContain("Comic");
});

it("retains the mounted saved reader while imperative reload is pending or fails", async () => {
  const ref = createRef<ArticleReaderHandle>();
  await act(() =>
    root.render(
      <ArticleReader
        ref={ref}
        htmlReaderView={mocks.appearance.htmlReaderView}
      />
    )
  );
  const original = mocks.html;
  expect(original).not.toBe("");
  let reject!: (error: Error) => void;
  mocks.load.mockImplementation(
    () =>
      new Promise((_, fail) => {
        reject = fail;
      })
  );
  let request!: Promise<void>;
  await act(() => {
    request = ref.current!.reload();
  });
  expect(mocks.html).toBe(original);
  const error = new Error("retrieval failed");
  await act(async () => {
    reject(error);
    await request;
  });
  expect(mocks.html).toBe(original);
  expect(mocks.sink.pushError).toHaveBeenCalledWith(error);
});

function bylineText() {
  return (
    new DOMParser()
      .parseFromString(mocks.html, "text/html")
      .querySelector("body > header > .xaga-reader-byline")?.textContent ?? null
  );
}

it.each(["summary", "reader"] as const)(
  "shows the same byline beneath the title in the %s view",
  async (view) => {
    mocks.appearance.htmlReaderView = view;
    mocks.article.publishedAt = "2024-03-01T12:00:00Z";
    mocks.platform.readArticleAuthors.mockResolvedValue(["Jane Doe", "Roe"]);
    await act(() => root.render(<ArticleReader htmlReaderView={view} />));
    expect(bylineText()).toMatch(/^By Jane Doe and Roe · .*2024/);
    expect(mocks.platform.readArticleAuthors).toHaveBeenCalledWith(
      expect.any(AbortSignal),
      "entry"
    );
  }
);

it("shows the single available byline field", async () => {
  mocks.platform.readArticleAuthors.mockResolvedValue(["Jane Doe"]);
  await act(() => root.render(<ArticleReader htmlReaderView="summary" />));
  expect(bylineText()).toBe("By Jane Doe");

  mocks.platform.readArticleAuthors.mockResolvedValue([]);
  mocks.article.publishedAt = "2024-03-01T12:00:00Z";
  await act(() => root.render(<ArticleReader htmlReaderView="reader" />));
  expect(bylineText()).toMatch(/2024/);
  expect(bylineText()).not.toContain("By");
});

it("omits the byline without a usable author or valid date", async () => {
  mocks.article.publishedAt = "not a date";
  await act(() => root.render(<ArticleReader htmlReaderView="summary" />));
  expect(bylineText()).toBeNull();
  expectReaderTitle("Comic");
  expect(mocks.sink.pushError).not.toHaveBeenCalled();
});

it("renders author markup as text", async () => {
  mocks.platform.readArticleAuthors.mockResolvedValue([
    "<img src=x onerror=alert(1)><script>alert(2)</script>",
  ]);
  await act(() => root.render(<ArticleReader htmlReaderView="summary" />));
  const readerDocument = new DOMParser().parseFromString(
    mocks.html,
    "text/html"
  );
  const byline = readerDocument.querySelector(
    "body > header > .xaga-reader-byline"
  );
  expect(byline?.children).toHaveLength(0);
  expect(byline?.textContent).toBe(
    "By <img src=x onerror=alert(1)><script>alert(2)</script>"
  );
});

it("keeps the article readable when the author lookup fails", async () => {
  mocks.platform.readArticleAuthors.mockRejectedValue(new Error("disk"));
  await act(() => root.render(<ArticleReader htmlReaderView="summary" />));
  expectReaderTitle("Comic");
  expect(bylineText()).toBeNull();
});

it("opens the article before its authors are known and adds them later", async () => {
  let finish!: (names: string[]) => void;
  mocks.platform.readArticleAuthors.mockReturnValue(
    new Promise<string[]>((resolve) => {
      finish = resolve;
    })
  );
  const opened = vi.fn();
  await act(() =>
    root.render(
      <ArticleReader htmlReaderView="reader" onArticleOpened={opened} />
    )
  );
  expectReaderTitle("Comic");
  expect(opened).toHaveBeenCalledWith("entry", "reader");
  const html = mocks.html;

  await act(async () => finish(["Jane Doe"]));
  expect(mocks.authors).toEqual(["Jane Doe"]);
  expect(mocks.html).toBe(html);
});
