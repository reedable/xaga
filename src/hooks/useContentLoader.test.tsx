import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackLoad } from "./useArticleLoads";
import { useContentLoader } from "./useContentLoader";

const mocks = vi.hoisted(() => ({
  platform: {
    readArticle: vi.fn(),
    readStoredPdf: vi.fn(),
    readStoredPdfById: vi.fn(),
    openStoredPdf: vi.fn(),
    isLibraryReadOnly: vi.fn(),
  },
  articles: { findArticleByUrl: vi.fn(), loadArticleByUrl: vi.fn() },
  router: { replaceEntry: vi.fn(), replaceMimeType: vi.fn() },
  sink: { pushError: vi.fn() },
  settings: { inlinePdfReader: true },
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("./useArticles", () => ({
  useArticles: () => mocks.articles,
  base64ToBytes: () => new Uint8Array([37, 80, 68, 70, 45]),
}));
vi.mock("./useRouter", () => ({ default: () => mocks.router }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("./useSettings", () => ({ useSettings: () => mocks.settings }));
vi.mock("../utils/ArticleLoadAttempt", () => ({
  default: {
    create: async () => ({
      runStep: async (_: string, fn: () => unknown) => fn(),
      complete: async () => {},
    }),
    localHistory: () => ({
      runStep: async (_: string, fn: () => unknown) => fn(),
      complete: async () => {},
    }),
  },
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
const tracked = vi.fn();
const trackLoad: TrackLoad = (url, signal, load) => {
  tracked(url, signal);
  return load();
};
let root: ReturnType<typeof createRoot>;
let hook: ReturnType<typeof useContentLoader>;
let controller: { current: AbortController };
function Host() {
  const value = useContentLoader(controller, trackLoad);
  useEffect(() => {
    hook = value;
  }, [value]);
  return null;
}
beforeEach(async () => {
  vi.clearAllMocks();
  mocks.settings.inlinePdfReader = true;
  mocks.platform.readStoredPdf.mockResolvedValue(null);
  mocks.platform.readStoredPdfById.mockResolvedValue(null);
  mocks.platform.openStoredPdf.mockResolvedValue(undefined);
  mocks.platform.isLibraryReadOnly.mockResolvedValue(false);
  mocks.articles.findArticleByUrl.mockResolvedValue(null);
  mocks.articles.loadArticleByUrl.mockResolvedValue({
    mimeType: "application/pdf",
    pdfBytes: new Uint8Array([37, 80, 68, 70, 45]),
    article: null,
  });
  URL.createObjectURL = vi.fn(() => "blob:pdf-test");
  URL.revokeObjectURL = vi.fn();
  controller = { current: new AbortController() };
  root = createRoot(document.createElement("div"));
  await act(() => root.render(<Host />));
});
afterEach(async () => {
  await act(() => root.unmount());
});
it("reuses the stored PDF without article lookup or network loading", async () => {
  mocks.platform.readStoredPdf.mockResolvedValue({
    pdfBase64: "JVBERi0=",
    pdfEntryId: "saved",
  });
  await act(() => hook.resolve("https://example.org/paper"));
  expect(mocks.articles.findArticleByUrl).not.toHaveBeenCalled();
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
  expect(hook.pdfBlobUrl).toBe("blob:pdf-test");
  expect(mocks.router.replaceMimeType).toHaveBeenCalledWith(
    "application/pdf",
    "saved"
  );
});
it("skips the stored resource request when the Entry has no reference", async () => {
  await act(() =>
    hook.resolve("https://example.org/article", false, true, undefined, {
      id: "saved",
      reference: null,
    })
  );
  expect(mocks.platform.readStoredPdf).not.toHaveBeenCalled();
  expect(mocks.platform.readStoredPdfById).not.toHaveBeenCalled();
  expect(mocks.articles.findArticleByUrl).toHaveBeenCalledOnce();
});

it.each([undefined, "../pdfs/8b0b64789b04"])(
  "looks up the saved resource by Entry ID for reference %s",
  async (reference) => {
    mocks.platform.readStoredPdfById.mockResolvedValue({
      pdfBase64: "JVBERi0=",
      pdfEntryId: "saved",
    });
    mocks.settings.inlinePdfReader = false;
    await act(() => root.render(<Host />));
    const url = "https://example.org/paper";
    await act(() =>
      hook.resolve(url, false, true, undefined, { id: "saved", reference })
    );
    expect(mocks.platform.readStoredPdf).not.toHaveBeenCalled();
    expect(mocks.platform.readStoredPdfById).toHaveBeenCalledWith(
      controller.current.signal,
      "saved"
    );
    expect(mocks.platform.openStoredPdf).toHaveBeenCalledWith(url, "saved");
  }
);

it("falls back to saved Markdown when by-ID lookup cannot resolve the resource", async () => {
  const article = { id: "saved", content: "saved body" };
  mocks.articles.findArticleByUrl.mockResolvedValue(article);
  await act(() =>
    hook.resolve("https://example.org/article", false, true, undefined, {
      id: "saved",
    })
  );
  expect(mocks.router.replaceEntry).toHaveBeenCalledWith(article);
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
});

it("opens the persisted PDF in the default app after ingestion", async () => {
  mocks.settings.inlinePdfReader = false;
  // Settings are read during render.
  await act(() => root.render(<Host />));
  await act(() => hook.resolve("https://example.org/paper"));
  expect(mocks.platform.openStoredPdf).toHaveBeenCalledWith(
    "https://example.org/paper"
  );
  expect(URL.createObjectURL).not.toHaveBeenCalled();
  expect(mocks.router.replaceMimeType).toHaveBeenCalledWith(
    "application/pdf",
    undefined
  );
});
it("refresh bypasses local PDF and article lookups", async () => {
  await act(() => hook.resolve("https://example.org/paper", true));
  expect(mocks.platform.readStoredPdf).not.toHaveBeenCalled();
  expect(mocks.articles.findArticleByUrl).not.toHaveBeenCalled();
  expect(mocks.articles.loadArticleByUrl).toHaveBeenCalledOnce();
});
it("unsupported downloads are not displayed or externally opened", async () => {
  mocks.articles.loadArticleByUrl.mockResolvedValue({
    blockedDownload: true,
    article: null,
  });
  await act(() => hook.resolve("https://example.org/archive"));
  expect(hook.blockedUrl).toBe("https://example.org/archive");
  expect(URL.createObjectURL).not.toHaveBeenCalled();
  expect(mocks.platform.openStoredPdf).not.toHaveBeenCalled();
});
it("cancellation after a cached read does not open or render its result", async () => {
  mocks.platform.readStoredPdf.mockImplementation(async () => {
    controller.current.abort();
    return { pdfBase64: "JVBERi0=" };
  });
  await act(() => hook.resolve("https://example.org/paper"));
  expect(URL.createObjectURL).not.toHaveBeenCalled();
  expect(mocks.platform.openStoredPdf).not.toHaveBeenCalled();
});

it("ingests a saved entry without article content through URL resolution", async () => {
  mocks.articles.findArticleByUrl.mockResolvedValue({
    id: "saved",
    content: "",
  });
  await act(() => hook.resolve("https://example.org/paper"));
  expect(mocks.articles.loadArticleByUrl).toHaveBeenCalled();
  expect(mocks.router.replaceMimeType).toHaveBeenCalledWith(
    "application/pdf",
    undefined
  );
});
it("uses saved Markdown without network loading", async () => {
  const article = { id: "saved", content: "saved body" };
  mocks.articles.findArticleByUrl.mockResolvedValue(article);
  await act(() => hook.resolve("https://example.org/article"));
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
  expect(mocks.router.replaceEntry).toHaveBeenCalledWith(article);
});

it("shows a stored summary before Reader permits live loading", async () => {
  const url = "https://example.org/article";
  const article = { id: "saved", content: "", summary: "Feed excerpt" };
  mocks.articles.findArticleByUrl.mockResolvedValue(article);

  await act(() => hook.resolve(url, false, false));
  expect(mocks.router.replaceEntry).toHaveBeenCalledWith(article);
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();

  await act(() => hook.resolve(url, false, true));
  expect(mocks.articles.loadArticleByUrl).toHaveBeenCalledOnce();
});

it.each([
  ["an unsaved page", null],
  ["an article saved without a summary", { id: "saved", content: "Body" }],
])("reports no summary for %s without loading it", async (_name, article) => {
  mocks.articles.findArticleByUrl.mockResolvedValue(article);
  let result: unknown;
  await act(async () => {
    result = await hook.resolve("https://example.org/article", false, false);
  });
  expect(result).toBe("no-summary");
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
});

it.each(["failure", "unsupported"])(
  "retains the displayed PDF after refresh %s",
  async (outcome) => {
    mocks.platform.readStoredPdf.mockResolvedValue({ pdfBase64: "JVBERi0=" });
    await act(() => hook.resolve("https://example.org/paper"));
    const blob = hook.pdfBlobUrl;
    if (outcome === "failure")
      mocks.articles.loadArticleByUrl.mockRejectedValue(new Error("failed"));
    else
      mocks.articles.loadArticleByUrl.mockResolvedValue({
        blockedDownload: true,
        article: null,
      });
    let result: unknown;
    await act(async () => {
      result = await hook.resolve("https://example.org/paper", true);
    });
    expect(result).toBe(false);
    expect(hook.pdfBlobUrl).toBe(blob);
    expect(hook.blockedUrl).toBeNull();
    expect(URL.revokeObjectURL).not.toHaveBeenCalled();
  }
);

it.each(["Trash", "a read-only library"])(
  "shows a downloaded body without saving it in %s",
  async (place) => {
    const article = {
      id: "saved",
      url: "https://example.org/article",
      content: "",
      isTrashed: place === "Trash",
    };
    mocks.platform.isLibraryReadOnly.mockResolvedValue(place !== "Trash");
    mocks.articles.findArticleByUrl.mockResolvedValue(article);
    mocks.articles.loadArticleByUrl.mockResolvedValue({
      article: null,
      mimeType: "text/html",
      unsaved: { markdown: "Downloaded body" },
    });
    let result: unknown;
    await act(async () => {
      result = await hook.resolve(article.url);
    });
    expect(result).toBe(true);
    expect(mocks.articles.loadArticleByUrl.mock.lastCall?.[3]).toBe(false);
    expect(hook.unsavedArticle?.content).toBe("Downloaded body");
  }
);

it.each([
  ["a page downloaded to open it", false],
  ["a reload", true],
])("tracks %s as a load", async (_name, refresh) => {
  const url = "https://example.org/article";
  await act(() => hook.resolve(url, refresh));
  expect(tracked).toHaveBeenCalledExactlyOnceWith(
    url,
    controller.current.signal
  );
});

it("does not track an article opened from its saved copy", async () => {
  mocks.articles.findArticleByUrl.mockResolvedValue({
    id: "saved",
    content: "saved body",
  });
  await act(() => hook.resolve("https://example.org/article"));
  expect(tracked).not.toHaveBeenCalled();
});

it("tracks the missing body of a saved-list article by its Entry ID", async () => {
  mocks.platform.readArticle.mockResolvedValue({
    id: "saved",
    url: "https://example.org/article",
    content: "",
  });
  await act(() => hook.resolve("", false, true, "saved"));
  expect(tracked).toHaveBeenCalledExactlyOnceWith(
    "saved",
    controller.current.signal
  );
});
