import { act } from "react";
import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import App from "./App";

const mocks = vi.hoisted(() => ({
  startupState: "loading" as
    | "loading"
    | "awaiting_library_choice"
    | "available"
    | "unavailable",
  index: { state: "ready" } as { state: string } | undefined,
  pushError: vi.fn(),
  platform: {
    onShutdown: vi.fn().mockResolvedValue(() => {}),
    onLibrarySwitching: vi.fn().mockResolvedValue(() => {}),
    getIndexRebuild: vi.fn().mockResolvedValue({ state: "idle" }),
    onIndexRebuildChanged: vi.fn().mockResolvedValue(() => {}),
    onReadingHistoryEnabled: vi.fn().mockResolvedValue(() => {}),
    onReadingHistoryCleared: vi.fn().mockResolvedValue(() => {}),
    getReadingHistoryEnabled: vi.fn().mockResolvedValue(false),
    setWindowTitle: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock("./hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.startupState,
}));
vi.mock("./providers/IndexStatusContext", () => ({
  useIndexStatus: () => mocks.index,
}));
vi.mock("./hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: mocks.pushError }),
}));
vi.mock("./hooks/useSettings", () => ({
  useSettings: () => ({ library: "/tmp/library" }),
}));
vi.mock("./platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("./hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => true,
}));
vi.mock("./components/sidebar/LibraryUpgradeControl", () => ({
  default: () => <div data-testid="library-choice" />,
}));
vi.mock("./AppLayout", () => ({
  AppLayout: () => <div data-testid="app-layout" />,
}));
vi.mock("./providers/CollectionFilterProvider", () => ({
  CollectionFilterProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/LibraryMatchesProvider", () => ({
  LibraryMatchesProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/ExpandedListProvider", () => ({
  ExpandedListProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/AllEntitiesCountsProvider", () => ({
  AllEntitiesCountsProvider: ({ children }: { children: ReactNode }) =>
    children,
}));
vi.mock("./providers/FeedsProvider", () => ({
  default: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/TopicsProvider", () => ({
  TopicsProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/TagsProvider", () => ({
  TagsProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/TagCountsProvider", () => ({
  TagCountsProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/FolderCountsProvider", () => ({
  FolderCountsProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/HistoryCountsProvider", () => ({
  HistoryCountsProvider: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("./providers/SitesProvider", () => ({
  SitesProvider: ({
    children,
    enabled,
  }: {
    children: ReactNode;
    enabled: boolean;
  }) => <div data-sites-enabled={String(enabled)}>{children}</div>,
}));

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.index = { state: "ready" };
  container = document.createElement("div");
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
});

async function renderWith(state: typeof mocks.startupState) {
  mocks.startupState = state;
  await act(async () => root.render(<App entryPoint="main" />));
}

it("waits while embedding startup is loading", async () => {
  await renderWith("loading");
  expect(container.querySelector("[data-testid='app-layout']")).toBeNull();
  expect(container.querySelector("[data-sites-enabled='false']")).toBeNull();
});

it("renders the main application when embeddings are available", async () => {
  await renderWith("available");
  expect(container.querySelector("[data-testid='app-layout']")).not.toBeNull();
  expect(container.querySelector("[data-sites-enabled='true']")).not.toBeNull();
});

it("keeps index-backed lists on when only the search model is unavailable", async () => {
  await renderWith("unavailable");
  expect(container.querySelector("[data-sites-enabled='true']")).not.toBeNull();
});

it("renders the main application when the index is unavailable", async () => {
  mocks.index = { state: "failed" };
  await renderWith("available");
  expect(container.querySelector("[data-testid='app-layout']")).not.toBeNull();
  expect(
    container.querySelector("[data-sites-enabled='false']")
  ).not.toBeNull();
});

vi.mock("./providers/SmartFoldersProvider", () => ({
  default: ({ children }: { children: ReactNode }) => children,
}));

vi.mock("./providers/FavoritesProvider", () => ({
  default: ({ children }: { children: ReactNode }) => children,
}));

it("keeps the library choice mounted ahead of model startup", async () => {
  await renderWith("awaiting_library_choice");
  expect(
    container.querySelector("[data-testid='library-choice']")
  ).not.toBeNull();
  expect(container.querySelector("[data-testid='app-layout']")).toBeNull();
});
