import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Inspector, type InspectorView } from "./Inspector";

const mocks = vi.hoisted(() => ({
  read: vi.fn(),
  readArticle: vi.fn(),
  saveComment: vi.fn(),
  pushError: vi.fn(),
  readOnly: false,
  addBookmark: vi.fn(),
  removeBookmark: vi.fn(),
  replaceAnnotation: vi.fn(),
  removeAnnotation: vi.fn(),
  bookmarkChanged: vi.fn(
    async (_callback: (entry: unknown) => void) => () => {}
  ),
}));
const platform = {
  readEntry: mocks.read,
  readArticleScope: mocks.readArticle,
  setArticleNote: mocks.saveComment,
  onBookmarkChanged: mocks.bookmarkChanged,
  addBookmark: mocks.addBookmark,
  removeBookmark: mocks.removeBookmark,
  replaceAnnotation: mocks.replaceAnnotation,
  removeAnnotation: mocks.removeAnnotation,
  onAnnotationChanged: async () => () => {},
  onAnnotationRemoved: async () => () => {},
  onAnnotationReplaced: async () => () => {},
};
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
const sink = { pushError: mocks.pushError };
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.mock("./RelatedEntityList", () => ({
  RelatedEntityList: ({ entityId }: { entityId: string }) => (
    <div>Related to {entityId}</div>
  ),
}));
vi.mock("./TopicMembership", () => ({
  TopicMembership: ({ entity }: { entity: { id: string } }) => (
    <div>Topics for {entity.id}</div>
  ),
}));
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
    />
  );
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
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
  const panel = document.getElementById(
    tab("inspector-topics").getAttribute("aria-controls")!
  );
  expect(panel?.getAttribute("aria-labelledby")).toBe(
    tab("inspector-topics").id
  );
  expect(panel?.hidden).toBe(false);
  expect(container.textContent).toContain("Topics for parent-article");
  await act(async () => root.render(<Host articleId="another-article" />));
  expect(tab("inspector-topics").getAttribute("aria-selected")).toBe("true");
  expect(container.textContent).toContain("Topics for another-article");
});

it("discards a late article lookup after navigation", async () => {
  let finish!: (article: { id: string }) => void;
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
        view="topics"
        onViewChange={() => {}}
      />
    )
  );
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "current" }}
        view="topics"
        onViewChange={() => {}}
      />
    )
  );
  await act(async () => {
    finish({ id: "old" });
  });
  expect(container.textContent).toContain("Topics for current");
  expect(container.textContent).not.toContain("Topics for old");
});

it("reports a failed article lookup without leaving a loading status indefinitely", async () => {
  const failure = new Error("unavailable");
  mocks.read.mockRejectedValueOnce(failure);
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "article" }}
        view="topics"
        onViewChange={() => {}}
      />
    )
  );
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
  expect(container.querySelector('[role="alert"]')).not.toBeNull();
  expect(container.querySelector('[role="status"]')).toBeNull();
});

it("exposes the Article Tags view", async () => {
  await act(async () => root.render(<Host articleId="article" />));
  expect(tab("inspector-tags")).toBeTruthy();
});

it("reads Annotation Topics from its parent file without substituting Article memberships", async () => {
  mocks.readArticle.mockResolvedValue({
    annotations: [{ id: "annotation", reference: "parent" }],
  });
  const target = { entryId: "parent", annotationId: "annotation" };
  await act(async () =>
    root.render(
      <Inspector target={target} view="related" onViewChange={() => {}} />
    )
  );
  expect(container.textContent).toContain("Related to annotation");
  expect(tab("inspector-tags")).toBeDefined();
  expect(container.textContent).toContain("Tags for parent/annotation");
  await act(async () =>
    root.render(
      <Inspector target={target} view="topics" onViewChange={() => {}} />
    )
  );
  expect(mocks.readArticle).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    "parent"
  );
  expect(mocks.read).not.toHaveBeenCalled();
  expect(container.textContent).toContain("Topics for annotation");
  expect(container.textContent).not.toContain("Topics for parent");
});

it("does not fall back to Article memberships when an Annotation is missing", async () => {
  mocks.readArticle.mockResolvedValue({ annotations: [] });
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "parent", annotationId: "missing" }}
        view="topics"
        onViewChange={() => {}}
      />
    )
  );
  expect(container.querySelector('[role="alert"]')).not.toBeNull();
  expect(mocks.read).not.toHaveBeenCalled();
});

it("preserves both tab contents and avoids repeating the target lookup on tab switches", async () => {
  await act(async () => root.render(<Host articleId="article" />));
  const panel = (tabId: string) =>
    document.getElementById(tab(tabId).getAttribute("aria-controls")!)!;
  const related = panel("inspector-related");
  const topics = panel("inspector-topics");
  const relatedContent = related.firstElementChild;
  const topicContent = topics.firstElementChild;
  expect(relatedContent).not.toBeNull();
  expect(topicContent).not.toBeNull();
  expect(mocks.read).toHaveBeenCalledTimes(1);
  await act(async () => tab("inspector-topics").click());
  await act(async () => tab("inspector-related").click());
  await act(async () => tab("inspector-topics").click());
  expect(related.firstElementChild).toBe(relatedContent);
  expect(topics.firstElementChild).toBe(topicContent);
  expect(mocks.read).toHaveBeenCalledTimes(1);
});

const swatch = (color: string) =>
  container.querySelector<HTMLButtonElement>(
    `[data-testid="inspector-palette"] [data-color="${color}"]`
  )!;
const renderColor = async (annotationId?: string) => {
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "parent", annotationId }}
        view="color"
        onViewChange={() => {}}
      />
    )
  );
};

it("shows and changes the article color using the bookmark operation", async () => {
  mocks.read.mockResolvedValue({ id: "parent", color: "blue" });
  mocks.addBookmark.mockResolvedValue({
    entry: { id: "parent", color: "red" },
    indexUpdated: true,
  });
  await renderColor();
  expect(swatch("blue").getAttribute("aria-pressed")).toBe("true");
  await act(async () => swatch("red").click());
  expect(mocks.addBookmark).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    "parent",
    "red"
  );
  expect(swatch("red").getAttribute("aria-pressed")).toBe("true");
});

it("retains the saved color and reports a failed write", async () => {
  mocks.read.mockResolvedValue({ id: "parent", color: "blue" });
  const failure = new Error("fixture write refused");
  mocks.addBookmark.mockRejectedValueOnce(failure);
  await renderColor();
  await act(async () => swatch("red").click());
  expect(swatch("blue").getAttribute("aria-pressed")).toBe("true");
  expect(swatch("red").disabled).toBe(false);
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
});

it("displays read-only color without enabling writes", async () => {
  mocks.readOnly = true;
  mocks.read.mockResolvedValue({ id: "parent", color: "violet" });
  await renderColor();
  expect(swatch("violet").getAttribute("aria-pressed")).toBe("true");
  expect(
    [
      ...container.querySelectorAll<HTMLButtonElement>(
        '[data-testid="inspector-palette"] button'
      ),
    ].every((button) => button.disabled)
  ).toBe(true);
  expect(mocks.addBookmark).not.toHaveBeenCalled();
});

it("updates the palette when the toolbar publishes a bookmark change", async () => {
  mocks.read.mockResolvedValue({ id: "parent", color: "blue" });
  await renderColor();
  await act(async () =>
    mocks.bookmarkChanged.mock.calls.at(-1)![0]({
      id: "parent",
      color: "green",
    })
  );
  expect(swatch("green").getAttribute("aria-pressed")).toBe("true");
});

it("replaces the explicit Annotation using its latest saved passage and comment", async () => {
  const annotation = {
    id: "annotation",
    reference: "parent",
    color: "blue",
    text: ["Passage"],
    occurrence: [1],
    content: "Latest comment",
  };
  mocks.readArticle.mockResolvedValueOnce({
    annotations: [{ ...annotation, content: "Earlier comment" }],
  });
  mocks.readArticle.mockResolvedValue({ annotations: [annotation] });
  mocks.replaceAnnotation.mockImplementation(
    async (_signal, _oldId, replacement) => ({ annotations: [replacement] })
  );
  await renderColor("annotation");
  await act(async () => swatch("red").click());
  expect(mocks.replaceAnnotation).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    annotation.id,
    expect.objectContaining({
      ...annotation,
      id: expect.any(String),
      color: "red",
    }),
    true
  );
  expect(mocks.replaceAnnotation.mock.calls.at(-1)![2].id).not.toBe(
    annotation.id
  );
  expect(mocks.addBookmark).not.toHaveBeenCalled();
  expect(swatch("red").getAttribute("aria-pressed")).toBe("true");
});

it("keeps the Annotation color when replacement fails", async () => {
  mocks.readArticle.mockResolvedValue({
    annotations: [{ id: "annotation", reference: "parent", color: "blue" }],
  });
  const failure = new Error("fixture replacement refused");
  mocks.replaceAnnotation.mockRejectedValueOnce(failure);
  await renderColor("annotation");
  await act(async () => swatch("red").click());
  expect(swatch("blue").getAttribute("aria-pressed")).toBe("true");
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
});

it("allows retrying bookmark removal when the saved change has not reached the index", async () => {
  mocks.read.mockResolvedValue({ id: "parent", color: "blue" });
  mocks.removeBookmark.mockResolvedValue({
    entry: { id: "parent" },
    indexUpdated: false,
  });
  await renderColor();
  const remove = () =>
    container.querySelector<HTMLButtonElement>(
      '[data-testid="remove-marking"]'
    )!;
  const confirm = () =>
    container.querySelector<HTMLButtonElement>(
      '[data-testid="confirm-remove"]'
    )!;
  await act(async () => remove().click());
  await act(async () => confirm().click());
  expect(remove().disabled).toBe(false);
  expect(swatch("blue").getAttribute("aria-pressed")).toBe("false");
  mocks.removeBookmark.mockResolvedValue({
    entry: { id: "parent" },
    indexUpdated: true,
  });
  await act(async () => remove().click());
  await act(async () => confirm().click());
  expect(mocks.removeBookmark).toHaveBeenCalledTimes(2);
  expect(remove().disabled).toBe(true);
});

it("does not publish an old target's completed color write over the new target", async () => {
  let finish!: (result: unknown) => void;
  mocks.read.mockResolvedValueOnce({ id: "parent", color: "blue" });
  mocks.addBookmark.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      })
  );
  await renderColor();
  await act(async () => swatch("red").click());
  mocks.read.mockResolvedValueOnce({ id: "next", color: "green" });
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "next" }}
        view="color"
        onViewChange={() => {}}
      />
    )
  );
  await act(async () =>
    finish({ entry: { id: "parent", color: "red" }, indexUpdated: true })
  );
  expect(swatch("green").getAttribute("aria-pressed")).toBe("true");
  expect(swatch("red").getAttribute("aria-pressed")).toBe("false");
});

const commentField = () =>
  container.querySelector<HTMLTextAreaElement>(
    'textarea[name="inspector-comment"]'
  )!;

async function changeComment(value: string) {
  await act(async () => {
    const field = commentField();
    field.focus();
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value"
    )!.set!.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

it("commits a draft to the original target without replacing the new target's comment", async () => {
  mocks.readArticle.mockImplementation(async (_signal, id) => ({
    id,
    note: id,
    annotations: [],
  }));
  let finish!: () => void;
  mocks.saveComment.mockImplementationOnce(
    (id, _annotationId, note) =>
      new Promise((resolve) => {
        finish = () => resolve({ id, note, annotations: [] });
      })
  );
  await act(async () => root.render(<Host articleId="first" />));
  await act(async () => tab("inspector-comment").click());
  await changeComment("Draft for first");
  await act(async () => root.render(<Host articleId="second" />));
  expect(commentField().value).toBe("second");
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "first",
    undefined,
    "Draft for first"
  );
  await act(async () => finish());
  expect(commentField().value).toBe("second");
});

it("shows the last saved passage comment after a rejected edit", async () => {
  const annotation = { id: "passage", content: "Committed comment" };
  mocks.readArticle.mockResolvedValue({
    id: "first",
    annotations: [annotation],
  });
  const failure = new Error("Comment write refused");
  mocks.saveComment.mockRejectedValueOnce(failure);
  await act(async () =>
    root.render(
      <Inspector
        target={{ entryId: "first", annotationId: "passage" }}
        view="comment"
        onViewChange={() => {}}
      />
    )
  );
  await changeComment("Rejected edit");
  await act(async () => commentField().blur());
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "first",
    "passage",
    "Rejected edit"
  );
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
  expect(commentField().value).toBe(annotation.content);
});

it("keeps a newer draft while an earlier save is pending and commits it next", async () => {
  const id = "article";
  mocks.readArticle.mockResolvedValue({
    id,
    note: "Original",
    annotations: [],
  });
  let finish!: () => void;
  mocks.saveComment
    .mockImplementationOnce(
      (_id, _annotationId, note) =>
        new Promise((resolve) => {
          finish = () => resolve({ id, note, annotations: [] });
        })
    )
    .mockImplementationOnce(async (_id, _annotationId, note) => ({
      id,
      note,
      annotations: [],
    }));
  await act(async () => root.render(<Host articleId={id} />));
  await act(async () => tab("inspector-comment").click());
  await changeComment("First save");
  await act(async () => commentField().blur());
  await changeComment("Second save");
  await act(async () => commentField().blur());
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    id,
    undefined,
    "First save"
  );
  expect(commentField().value).toBe("Second save");
  await act(async () => finish());
  expect(mocks.saveComment).toHaveBeenLastCalledWith(
    id,
    undefined,
    "Second save"
  );
  expect(commentField().value).toBe("Second save");
});
