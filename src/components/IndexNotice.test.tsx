import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { EmbeddingStartupState, IndexStatus } from "../platform/Platform";
import { RelatedEntityList } from "./content/RelatedEntityList";
import { SimilarTopics } from "./content/SimilarTopics";
import { IndexNotice } from "./IndexNotice";
import { ModelDownloadControl } from "./ModelDownloadControl";
import { SearchResultList } from "./search/SearchResultList";

const mocks = vi.hoisted(() => {
  const event = () => () => {};
  return {
    index: { state: "ready", missing: "nothing" } as unknown,
    model: "available" as string,
    readOnly: false,
    sink: { pushError: vi.fn() },
    platform: {
      queryByText: vi.fn(),
      queryByEntity: vi.fn(),
      listSimilarTopics: vi.fn(),
      getModelDownloadPrompt: vi.fn().mockResolvedValue(false),
    },
    events: {
      onUnreadChanged: event,
      onBookmarkChanged: event,
      onAnnotationChanged: event,
      onAnnotationReplaced: event,
      onEmbeddingsChanged: event,
    },
    router: { selectEntity: vi.fn(), clearSearch: vi.fn(), state: {} },
    feeds: { feeds: [] },
  };
});
vi.mock("../providers/IndexStatusContext", () => ({
  useIndexStatus: () => mocks.index,
}));
vi.mock("../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.model,
}));
vi.mock("../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../hooks/useEvents", () => ({ useEvents: () => mocks.events }));
vi.mock("../hooks/useRouter", () => ({ default: () => mocks.router }));
vi.mock("../hooks/useFeeds", () => ({ useFeeds: () => mocks.feeds }));
vi.mock("../hooks/useWindowDrag", () => ({ useWindowDrag: () => ({}) }));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("./SearchInput", () => ({ SearchInput: () => null }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
const setStatus = (index: IndexStatus, model: EmbeddingStartupState) => {
  mocks.index = index;
  mocks.model = model;
};
const render = (node: ReactNode) => act(async () => root.render(node));
const find = (id: string) =>
  document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const ready: IndexStatus = { state: "ready", missing: "nothing" };

beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  setStatus(ready, "available");
  mocks.platform.queryByText.mockResolvedValue([]);
  mocks.platform.queryByEntity.mockResolvedValue([]);
  mocks.platform.listSimilarTopics.mockResolvedValue([]);
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.useRealTimers();
});

const search = () => <SearchResultList searchQuery="garden" />;
const related = () => <RelatedEntityList entityId="article" />;
const similar = () => (
  <SimilarTopics
    entityId="article"
    refreshOnEmbeddingChange={false}
    onSelect={() => {}}
  />
);
const views = [
  ["Text Search", search, mocks.platform.queryByText],
  ["related items", related, mocks.platform.queryByEntity],
  ["similar Topics", similar, mocks.platform.listSimilarTopics],
] as const;

it.each(views)(
  "%s follows the index status and reads once it is ready",
  async (_name, view, read) => {
    for (const state of ["preparing", "not_built", "failed"] as const) {
      setStatus({ state }, "available");
      await render(view());
      expect(find("index-notice")?.dataset.problem).toBe(state);
      expect(find("index-notice")?.getAttribute("role")).toBe("status");
      expect(read).not.toHaveBeenCalled();
    }
    for (const missing of ["rows", "vectors"] as const) {
      setStatus({ state: "ready", missing }, "available");
      await render(view());
      expect(find("index-notice")?.dataset.problem).toBe("incomplete");
      expect(read).toHaveBeenCalled();
    }
    setStatus(ready, "available");
    await render(view());
    expect(find("index-notice")).toBeNull();
  }
);

it.each(views)(
  "%s reports a failed read and can retry",
  async (_, view, read) => {
    vi.useFakeTimers();
    read.mockRejectedValue(new Error("fixture read failure"));
    await render(view());
    await act(async () => vi.advanceTimersByTimeAsync(20_000));
    expect(find("read-error")).not.toBeNull();
    read.mockResolvedValue([]);
    await act(async () => find("retry-read")!.click());
    await act(async () => vi.advanceTimersByTimeAsync(20_000));
    expect(find("read-error")).toBeNull();
  }
);

it("keeps search results when reading the same search again fails", async () => {
  const entry = {
    __kind: "entry",
    id: "garden",
    title: "Garden",
    url: "https://example.org",
    createdAt: "2026-01-01",
  };
  mocks.platform.queryByText.mockResolvedValue([entry]);
  setStatus({ state: "ready", missing: "vectors" }, "available");
  await render(search());
  expect(container.textContent).toContain("Garden");
  mocks.platform.queryByText.mockRejectedValue(new Error("fixture failure"));
  setStatus(ready, "available");
  await render(search());
  expect(find("read-error")).not.toBeNull();
  expect(container.textContent).toContain("Garden");
});

it("describes a missing or failed model as a model problem only in Text Search", async () => {
  const texts = new Set<string>();
  for (const model of ["missing", "initializing", "unavailable"] as const) {
    setStatus(ready, model);
    await render(
      <>
        {search()}
        {related()}
      </>
    );
    expect(find("index-notice")).toBeNull();
    texts.add(find("search-model-status")!.textContent!);
  }
  expect(texts.size).toBe(3);
  expect(mocks.platform.queryByEntity).toHaveBeenCalled();
});

it("says what an unbuilt or failed index needs in each library", async () => {
  for (const problem of ["not_built", "failed"] as const) {
    const texts = new Set<string>();
    for (const [model, readOnly] of [
      ["available", true],
      ["missing", false],
      ["available", false],
    ] as const) {
      mocks.model = model;
      mocks.readOnly = readOnly;
      await render(<IndexNotice problem={problem} />);
      texts.add(container.textContent!);
    }
    expect(texts.size).toBe(3);
  }
});

it("reports a failed index once, in place of the model, until dismissed", async () => {
  setStatus({ state: "failed" }, "unavailable");
  await render(<ModelDownloadControl state="unavailable" />);
  expect(find("index-unavailable")?.dataset.severity).toBe("error");
  expect(find("model-setup-status")).toBeNull();
  await act(async () => find("dismiss-notification")!.click());
  expect(find("index-unavailable")).toBeNull();
  expect(find("model-setup-status")).toBeNull();

  setStatus(ready, "unavailable");
  await render(<ModelDownloadControl state="unavailable" />);
  expect(find("model-setup-status")).not.toBeNull();

  setStatus({ state: "failed" }, "missing");
  await render(<ModelDownloadControl state="missing" />);
  expect(find("index-unavailable")).toBeNull();
  expect(find("open-model-download")).not.toBeNull();
});
