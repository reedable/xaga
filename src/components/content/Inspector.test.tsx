import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Inspector, type InspectorView } from "./Inspector";

const mocks = vi.hoisted(() => ({
  read: vi.fn(),
  readArticle: vi.fn(),
  pushError: vi.fn(),
  bookmarkChanged: vi.fn(
    async (_callback: (entry: unknown) => void) => () => {}
  ),
}));
const platform = {
  readEntry: mocks.read,
  readArticleScope: mocks.readArticle,
  onBookmarkChanged: mocks.bookmarkChanged,
  onAnnotationChanged: async () => () => {},
  onAnnotationRemoved: async () => () => {},
  onAnnotationReplaced: async () => () => {},
};
const sink = { pushError: mocks.pushError };
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.mock("./RelatedEntityList", () => ({
  RelatedEntityList: ({ entityId }: { entityId: string }) => (
    <div>Related to {entityId}</div>
  ),
}));
vi.mock("./SimilarTopics", () => ({ SimilarTopics: () => null }));
vi.mock("./EntityTags", () => ({
  EntityTags: ({
    entryId,
    annotationId,
  }: {
    entryId: string;
    annotationId?: string;
  }) => (
    <div>
      Tags for {entryId}
      {annotationId ? `/${annotationId}` : ""}
    </div>
  ),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
function Host({ articleId }: { articleId: string }) {
  const [view, setView] = useState<InspectorView>("related");
  return (
    <Inspector
      target={{ entryId: articleId }}
      view={view}
      onViewChange={setView}
      onSelectTopic={() => {}}
    />
  );
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.read.mockImplementation(async (_signal, id) => ({ id }));
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});
const tab = (name: string) =>
  [...container.querySelectorAll<HTMLButtonElement>('[role="tab"]')].find(
    (button) => button.getAttribute("data-testid") === name
  )!;

it("switches views by keyboard and retains the selection across article navigation", async () => {
  await act(async () => root.render(<Host articleId="parent-article" />));
  expect(container.textContent).toContain("Related to parent-article");
  await act(async () => {
    tab("inspector-related").focus();
    tab("inspector-related").dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true })
    );
  });
  expect(tab("inspector-topics").getAttribute("aria-selected")).toBe("true");
  await act(async () => {
    tab("inspector-topics").dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true })
    );
  });
  expect(tab("inspector-tags").getAttribute("aria-selected")).toBe("true");
  const panel = document.getElementById(
    tab("inspector-tags").getAttribute("aria-controls")!
  );
  expect(panel?.getAttribute("aria-labelledby")).toBe(tab("inspector-tags").id);
  expect(panel?.hidden).toBe(false);
  expect(container.textContent).toContain("Tags for parent-article");
  await act(async () => root.render(<Host articleId="another-article" />));
  expect(tab("inspector-tags").getAttribute("aria-selected")).toBe("true");
  expect(container.textContent).toContain("Tags for another-article");
});

it("discards a late article lookup after navigation", async () => {
  let finish!: (article: { id: string; isTrashed: boolean }) => void;
  mocks.read.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      })
  );
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "old" }}
        view="tags"
        onViewChange={() => {}}
        onSelectTopic={() => {}}
      />
    )
  );
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "current" }}
        view="tags"
        onViewChange={() => {}}
        onSelectTopic={() => {}}
      />
    )
  );
  await act(async () => {
    finish({ id: "old", isTrashed: true });
  });
  expect(container.textContent).toContain("Tags for current");
  expect(container.textContent).not.toContain("Restore this article");
});

it("reports a failed article lookup without leaving a loading status indefinitely", async () => {
  const failure = new Error("unavailable");
  mocks.read.mockRejectedValueOnce(failure);
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "article" }}
        view="tags"
        onViewChange={() => {}}
        onSelectTopic={() => {}}
      />
    )
  );
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
  expect(container.querySelector('[role="status"]')).toBeNull();
});

it("exposes the Article Tags view", async () => {
  await act(async () => root.render(<Host articleId="article" />));
  expect(tab("inspector-tags")).toBeTruthy();
});

it("preserves both tab contents and avoids repeating the target lookup on tab switches", async () => {
  await act(async () => root.render(<Host articleId="article" />));
  const panel = (tabId: string) =>
    document.getElementById(tab(tabId).getAttribute("aria-controls")!)!;
  const related = panel("inspector-related");
  const tags = panel("inspector-tags");
  const relatedContent = related.firstElementChild;
  const tagContent = tags.firstElementChild;
  expect(relatedContent).not.toBeNull();
  expect(tagContent).not.toBeNull();
  expect(mocks.read).toHaveBeenCalledTimes(1);
  await act(async () => tab("inspector-tags").click());
  await act(async () => tab("inspector-related").click());
  await act(async () => tab("inspector-tags").click());
  expect(related.firstElementChild).toBe(relatedContent);
  expect(tags.firstElementChild).toBe(tagContent);
  expect(mocks.read).toHaveBeenCalledTimes(1);
});
