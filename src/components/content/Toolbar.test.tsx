import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackLoad } from "../../hooks/useArticleLoads";
import { Toolbar } from "./Toolbar";

const mocks = vi.hoisted(() => ({
  readOnly: false,
  bookmarkChanged: undefined as
    | undefined
    | ((entry: import("../../types").Entry) => void),
  favorites: [] as Array<{ type: "entry"; id: string }>,
  setFavorite: vi.fn(),
  read: vi.fn(),
  favorite: vi.fn(),
  sink: { pushError: vi.fn() },
  platform: {
    openUrl: vi.fn(),
    readArticle: vi.fn(),
    readArticleScope: vi.fn(),
    readEntryImages: vi.fn(),
    setEntryFavorite: vi.fn(),
    setArticleTrashed: vi.fn(),
    onEntryFavoriteChanged: vi.fn().mockResolvedValue(() => {}),
  },
  events: {
    onBookmarkChanged: (
      handler: (entry: import("../../types").Entry) => void
    ) => {
      mocks.bookmarkChanged = handler;
      return () => {};
    },
    onUnreadChanged: () => () => {},
    onFaviconChanged: () => () => {},
  },
  router: {
    state: { entryId: "article", url: "https://example.org" } as {
      entryId?: string;
      url?: string;
    },
    selectUrl: vi.fn(),
    invokeSearch: vi.fn(),
    clearSearch: vi.fn(),
  },
  bookmarks: {
    loading: false,
    error: null,
    addBookmark: vi.fn(),
    removeBookmark: vi.fn(),
  },
  entries: { markEntryRead: vi.fn(), markEntryUnread: vi.fn() },
  articles: { loadArticleByUrl: vi.fn(), loading: false },
}));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => mocks.platform,
}));
vi.mock("../../hooks/useRouter", () => ({ default: () => mocks.router }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => "available",
}));
vi.mock("../../hooks/useBookmarks", () => ({
  useBookmarks: () => mocks.bookmarks,
}));
vi.mock("../../hooks/useEntries", () => ({ default: () => mocks.entries }));
vi.mock("../../hooks/useArticles", () => ({
  useArticles: () => mocks.articles,
}));
vi.mock("../../hooks/useEvents", async (original) => ({
  ...(await original<typeof import("../../hooks/useEvents")>()),
  useEvents: () => mocks.events,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
const article = {
  __kind: "entry",
  id: "article",
  title: "Article",
  createdAt: "2026-10-29",
  url: "https://example.org",
  content: "body",
  annotations: [],
  isFavorite: false,
};
beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  mocks.router.state = { entryId: "article", url: "https://example.org" };
  mocks.favorites = [];
  mocks.setFavorite.mockImplementation(async (target, favorited) => {
    mocks.favorites = favorited ? [target] : [];
  });
  mocks.platform.readArticle.mockResolvedValue(article);
  mocks.platform.readArticleScope.mockResolvedValue({
    ...article,
    annotations: [],
  });
  mocks.platform.readEntryImages.mockResolvedValue([null]);
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});
const button = (label: string) =>
  container.querySelector<HTMLButtonElement>(`button[data-testid="${label}"]`)!;
const menuItem = (label: string) =>
  Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
    (item) => item.getAttribute("data-testid") === label
  );
const tracked = vi.fn();
const trackLoad: TrackLoad = (url, signal, load) => {
  tracked(url, signal);
  return load();
};
async function render() {
  await act(async () =>
    root.render(<Toolbar trackLoad={trackLoad} reload={null} />)
  );
}

it("opens the original site after a URL load fails without a saved article", async () => {
  mocks.router.state = { url: "https://example.org/failed" };
  await render();
  expect(button("original-site").disabled).toBe(false);
  await act(async () => button("original-site").click());
  expect(mocks.articles.loadArticleByUrl).toHaveBeenCalledWith(
    "https://example.org/failed",
    true
  );
  expect(tracked).toHaveBeenCalledWith(
    "https://example.org/failed",
    expect.any(AbortSignal)
  );
});

it("opens the original site even when reading the saved article fails", async () => {
  mocks.platform.readArticle.mockRejectedValue(new Error("Read failed"));
  await render();
  expect(button("original-site").disabled).toBe(false);
  await act(async () => button("original-site").click());
  expect(mocks.articles.loadArticleByUrl).toHaveBeenCalledWith(
    "https://example.org",
    true
  );
});

it("disables the original site action when no URL is selected", async () => {
  mocks.router.state = {};
  await render();
  expect(button("original-site").disabled).toBe(true);
  await act(async () => button("original-site").click());
  expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
});

it("favorites and unpins through the platform using committed state", async () => {
  await render();
  await act(async () => button("share").click());
  await act(async () => menuItem("favorite-toggle")!.click());
  expect(mocks.setFavorite).not.toHaveBeenCalled();
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('[role="dialog"] [data-testid="add"]')!
      .click()
  );
  expect(mocks.setFavorite).toHaveBeenLastCalledWith(
    { type: "entry", id: "article" },
    true,
    { parent: null, moveExisting: false }
  );
  await act(async () => button("share").click());
  expect(menuItem("favorite-toggle")).not.toBeUndefined();
  await act(async () => menuItem("favorite-toggle")!.click());
  expect(mocks.setFavorite).toHaveBeenLastCalledWith(
    { type: "entry", id: "article" },
    false
  );
  await act(async () => button("share").click());
  expect(menuItem("favorite-toggle")).not.toBeUndefined();
});
it("disables savingFavorite in read-only mode", async () => {
  mocks.readOnly = true;
  await render();
  await act(async () => button("share").click());
  expect(menuItem("favorite-toggle")!.getAttribute("aria-disabled")).toBe(
    "true"
  );
  expect(mocks.setFavorite).not.toHaveBeenCalled();
});

it.each([
  "../metadata/favicons/0123456789ab",
  "../images/article/0123456789ab",
])(
  "displays cached favicon %s through local IPC in read-only mode",
  async (reference) => {
    mocks.readOnly = true;
    mocks.platform.readArticle.mockResolvedValue({
      ...article,
      favicon: reference,
    });
    mocks.platform.readEntryImages.mockResolvedValue([
      "data:image/png;base64,local",
    ]);
    await render();
    expect(mocks.platform.readEntryImages).toHaveBeenCalledWith(
      expect.any(AbortSignal),
      "article",
      [reference]
    );
    expect(container.querySelector("img")?.getAttribute("src")).toBe(
      "data:image/png;base64,local"
    );
    expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
  }
);

it.each([
  "https://example.org/icon.png",
  "../metadata/favicons/0123456789ab",
  "../images/foreign/0123456789ab",
  "../images/article/../../private.png",
])(
  "never renders an unavailable or edited favicon as a direct URL: %s",
  async (reference) => {
    mocks.platform.readArticle.mockResolvedValue({
      ...article,
      favicon: reference,
    });
    await render();
    expect(container.querySelector("img")).toBeNull();
    expect(mocks.articles.loadArticleByUrl).not.toHaveBeenCalled();
    if (reference.startsWith("https:"))
      expect(mocks.platform.readEntryImages).not.toHaveBeenCalled();
    expect(mocks.sink.pushError).toHaveBeenCalled();
  }
);
it("reports a refused favorite without displaying it as persisted", async () => {
  await render();
  const error = { code: "E_READ_ONLY", message: "Read-only library" };
  mocks.setFavorite.mockRejectedValueOnce(error);
  await act(async () => button("share").click());
  await act(async () => menuItem("favorite-toggle")!.click());
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('[role="dialog"] [data-testid="add"]')!
      .click()
  );
  expect(mocks.sink.pushError).toHaveBeenCalledWith(error);
  expect(
    document.querySelector('[role="dialog"] [data-testid="add"]')
  ).not.toBeNull();
});

vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => ({
    favorites: mocks.favorites,
    tree: [],
    setFavorite: mocks.setFavorite,
  }),
}));

it("stops a running reload with the button that started it", async () => {
  const reload = vi.fn();
  const stopLoading = vi.fn();
  await act(async () =>
    root.render(<Toolbar trackLoad={trackLoad} reload={reload} />)
  );
  const refresh = button("refresh");
  const reloadIcon = refresh.innerHTML;
  const reloadTitle = refresh.title;
  expect(refresh.parentElement?.nextElementSibling?.getAttribute("role")).toBe(
    "status"
  );
  expect(container.querySelector('[role="status"]')?.textContent).toBe("");
  await act(() => refresh.click());
  expect(reload).toHaveBeenCalledOnce();

  await act(async () =>
    root.render(
      <Toolbar
        trackLoad={trackLoad}
        reload={reload}
        reloading
        stopLoading={stopLoading}
      />
    )
  );
  // The same element, so it keeps the focus.
  expect(button("refresh")).toBe(refresh);
  expect(refresh.disabled).toBe(false);
  expect(refresh.innerHTML).not.toBe(reloadIcon);
  expect(refresh.title).not.toBe(reloadTitle);
  expect(refresh.getAttribute("aria-label")).toBe(refresh.title);
  expect(container.querySelector('[role="status"]')?.textContent).toMatch(/\S/);
  // The second click of a double-click on Reload does not stop it.
  await act(() =>
    refresh.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 }))
  );
  expect(stopLoading).not.toHaveBeenCalled();
  await act(() => refresh.click());
  expect(stopLoading).toHaveBeenCalledOnce();
  expect(reload).toHaveBeenCalledOnce();
});

const paletteButton = (label: string) =>
  document.querySelector<HTMLButtonElement>(
    `[role="dialog"][data-testid="bookmark-palette"] button[data-color="${label}"], [role="dialog"] button[data-testid="${label}"]`
  )!;
it("assigns, recolors, and removes a bookmark without losing article context", async () => {
  mocks.bookmarks.addBookmark.mockImplementation(async (entry, color) => ({
    entry: { ...entry, color },
    indexUpdated: true,
  }));
  mocks.bookmarks.removeBookmark.mockImplementation(async (entry) => ({
    entry: { ...entry, color: undefined },
    indexUpdated: true,
  }));
  await render();
  await act(async () => button("bookmark-toggle").click());
  expect(
    document.querySelector('[role="dialog"][data-testid="bookmark-palette"]')
  ).not.toBeNull();
  expect(
    document.activeElement?.querySelector('[data-testid="bookmark-palette"]')
  ).not.toBeNull();
  await act(async () => paletteButton("blue").click());
  expect(mocks.bookmarks.addBookmark).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: "article" }),
    "blue"
  );
  expect(button("bookmark-toggle")).not.toBeNull();
  await act(async () => button("bookmark-toggle").click());
  expect(paletteButton("blue").getAttribute("aria-pressed")).toBe("true");
  await act(async () => paletteButton("violet").click());
  expect(mocks.bookmarks.addBookmark).toHaveBeenLastCalledWith(
    expect.objectContaining({ color: "blue" }),
    "violet"
  );
  await act(async () => button("bookmark-toggle").click());
  await act(async () => paletteButton("remove-marking").click());
  const confirmation = Array.from(
    document.querySelectorAll<HTMLButtonElement>("button")
  ).find((item) => item.getAttribute("data-testid") === "confirm-remove")!;
  await act(async () => confirmation.click());
  expect(mocks.bookmarks.removeBookmark).toHaveBeenCalledOnce();
  expect(button("bookmark-toggle")).not.toBeNull();
  expect(mocks.router.selectUrl).not.toHaveBeenCalled();
});
it("reflects external color-to-color bookmark events", async () => {
  await render();
  await act(async () =>
    mocks.bookmarkChanged?.({ ...article, __kind: "entry", color: "green" })
  );
  await act(async () => button("bookmark-toggle").click());
  expect(paletteButton("green").getAttribute("aria-pressed")).toBe("true");
  await act(async () =>
    mocks.bookmarkChanged?.({ ...article, __kind: "entry", color: "orange" })
  );
  expect(paletteButton("orange").getAttribute("aria-pressed")).toBe("true");
});
it("disables article color changes in read-only mode", async () => {
  mocks.readOnly = true;
  await render();
  await act(async () => button("bookmark-toggle").click());
  expect(paletteButton("blue").disabled).toBe(true);
  expect(mocks.bookmarks.addBookmark).not.toHaveBeenCalled();
});

it("dismisses the swatch popup with Escape and restores toolbar focus", async () => {
  await render();
  button("bookmark-toggle").focus();
  await act(async () => button("bookmark-toggle").click());
  await act(async () => {
    document.activeElement?.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
    );
    await new Promise((resolve) => setTimeout(resolve, 250));
  });
  expect(
    document.querySelector('[role="dialog"][data-testid="bookmark-palette"]')
  ).toBeNull();
  expect(document.activeElement).toBe(button("bookmark-toggle"));
  expect(mocks.bookmarks.addBookmark).not.toHaveBeenCalled();
});

it("keeps Share visible and opens its ordered browser and QR actions", async () => {
  await render();
  const share = button("share");
  expect(share.className).not.toContain("RevealOnHover");
  await act(async () => share.click());
  const items = Array.from(
    document.querySelectorAll<HTMLElement>('[role="menuitem"]')
  );
  expect(items.map((item) => item.getAttribute("data-testid"))).toEqual([
    "open-browser",
    "show-qr",
    "favorite-toggle",
    "toggle-read",
    "move-article-to-trash",
  ]);
  expect(items[1].nextElementSibling?.tagName).toBe("HR");
  expect(items[3].nextElementSibling?.tagName).toBe("HR");
  await act(async () => items[0].click());
  expect(mocks.platform.openUrl).toHaveBeenCalledWith("https://example.org");
  await act(async () => share.click());
  await act(async () =>
    document.querySelectorAll<HTMLElement>('[role="menuitem"]')[1].click()
  );
  expect(document.querySelector('[class*="QrPopover"] svg')).not.toBeNull();
});

it("marks the article unread from Share and closes the menu", async () => {
  await render();
  await act(async () => button("share").click());
  await act(async () => menuItem("toggle-read")!.click());
  expect(mocks.entries.markEntryUnread).toHaveBeenCalledWith("article");
  expect(button("share").getAttribute("aria-expanded")).toBe("false");
});

it("omits Refresh, Share, bookmark and details for an article in Trash and places the Trash status after the view menu", async () => {
  mocks.platform.readArticle.mockResolvedValue({
    ...article,
    isTrashed: true,
  });
  await act(async () =>
    root.render(
      <Toolbar
        trackLoad={trackLoad}
        reload={vi.fn()}
        onOpenInspector={vi.fn()}
        articleView={{ value: "reader", onChange: vi.fn() }}
      />
    )
  );
  for (const id of ["refresh", "share", "bookmark-toggle", "article-details"])
    expect(button(id)).toBeNull();
  const view = container.querySelector('[data-testid="article-view"]')!;
  const status = Array.from(container.querySelectorAll('[role="status"]')).find(
    (element) => element.textContent?.trim()
  );
  const restore = button("restore-article");
  expect(status).toBeDefined();
  expect(restore).not.toBeNull();
  expect(
    view.compareDocumentPosition(status!) & Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
  expect(status!.nextElementSibling).toBe(restore);
  expect(button("original-site").disabled).toBe(true);
});

it("places the Trash status and Restore together when the view menu is absent", async () => {
  mocks.platform.readArticle.mockResolvedValue({
    ...article,
    isTrashed: true,
  });
  await act(async () =>
    root.render(<Toolbar trackLoad={trackLoad} reload={null} />)
  );
  expect(button("restore-article").previousElementSibling?.textContent).toMatch(
    /\S/
  );
});

it("moves focus to Restore when Move to Trash removes the Share button", async () => {
  mocks.platform.setArticleTrashed.mockResolvedValue({
    ...article,
    isTrashed: true,
  });
  await render();
  await act(async () => button("share").click());
  await act(async () => menuItem("move-article-to-trash")!.click());
  expect(mocks.platform.setArticleTrashed).toHaveBeenCalledWith(
    "article",
    true
  );
  expect(button("share")).toBeNull();
  expect(document.activeElement).toBe(button("restore-article"));
});

it("keeps Share and does not take focus when Move to Trash fails", async () => {
  mocks.platform.setArticleTrashed.mockRejectedValue(new Error("failed"));
  await render();
  await act(async () => button("share").click());
  await act(async () => menuItem("move-article-to-trash")!.click());
  expect(button("share")).not.toBeNull();
  expect(button("restore-article")).toBeNull();
  expect(mocks.sink.pushError).toHaveBeenCalled();
});
