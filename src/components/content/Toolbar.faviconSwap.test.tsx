import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import type { Article } from "../../types";
import { Toolbar } from "./Toolbar";

const mocks = vi.hoisted(() => ({
  faviconChanged: undefined as undefined | ((article: Article) => void),
  sink: { pushError: vi.fn() },
  platform: {
    readArticle: vi.fn(),
    readArticleScope: vi.fn(),
    readEntryImages: vi.fn(),
  },
  events: {
    onBookmarkChanged: () => () => {},
    onUnreadChanged: () => () => {},
    onFaviconChanged: (handler: (article: Article) => void) => {
      mocks.faviconChanged = handler;
      return () => {};
    },
  },
  router: { state: { entryId: "article", url: "https://example.org" } },
  favorites: { favorites: [], tree: [], setFavorite: vi.fn() },
}));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => mocks.platform,
}));
vi.mock("../../hooks/useRouter", () => ({ default: () => mocks.router }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => "available",
}));
vi.mock("../../hooks/useBookmarks", () => ({
  useBookmarks: () => ({ loading: false, error: null }),
}));
vi.mock("../../hooks/useEntries", () => ({ default: () => ({}) }));
vi.mock("../../hooks/useArticles", () => ({ useArticles: () => ({}) }));
vi.mock("../../hooks/useEvents", async (original) => ({
  ...(await original<typeof import("../../hooks/useEvents")>()),
  useEvents: () => mocks.events,
}));
vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => mocks.favorites,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

it("shows a site icon that was replaced at the same reference", async () => {
  const article = {
    __kind: "entry",
    id: "article",
    title: "Article",
    createdAt: "2026-10-29",
    url: "https://example.org",
    content: "body",
    annotations: [],
    isFavorite: false,
    favicon: "../metadata/favicons/0123456789ab",
  };
  mocks.platform.readArticle.mockResolvedValue(article);
  mocks.platform.readArticleScope.mockResolvedValue(article);
  mocks.platform.readEntryImages.mockResolvedValue([
    "data:image/png;base64,old",
  ]);
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () =>
    root.render(<Toolbar trackLoad={(_, __, load) => load()} reload={null} />)
  );
  const icon = () => container.querySelector("img")?.getAttribute("src");
  expect(icon()).toBe("data:image/png;base64,old");

  mocks.platform.readEntryImages.mockResolvedValue([
    "data:image/png;base64,new",
  ]);
  await act(async () =>
    mocks.faviconChanged!({ ...article } as unknown as Article)
  );
  expect(icon()).toBe("data:image/png;base64,new");

  // Another article's load can also replace it.
  mocks.platform.readEntryImages.mockResolvedValue([
    "data:image/png;base64,newer",
  ]);
  await act(async () =>
    mocks.faviconChanged!({ ...article, id: "other" } as unknown as Article)
  );
  expect(icon()).toBe("data:image/png;base64,newer");
  expect(mocks.sink.pushError).not.toHaveBeenCalled();
  await act(async () => root.unmount());
  container.remove();
});
