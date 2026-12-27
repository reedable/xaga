import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ArticleComment } from "./ArticleComment";

const mocks = vi.hoisted(() => ({
  readArticle: vi.fn(),
  saveComment: vi.fn(),
  pushError: vi.fn(),
}));
const platform = {
  readArticleScope: mocks.readArticle,
  setArticleComment: mocks.saveComment,
};
const sink = { pushError: mocks.pushError };
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
beforeEach(() => {
  vi.resetAllMocks();
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const commentField = () =>
  container.querySelector<HTMLTextAreaElement>(
    'textarea[name="article-comment"]'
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
    comment: id,
    annotations: [],
  }));
  let finish!: () => void;
  mocks.saveComment.mockImplementationOnce(
    (id, _annotationId, comment) =>
      new Promise((resolve) => {
        finish = () => resolve({ id, comment, annotations: [] });
      })
  );
  await act(async () =>
    root.render(<ArticleComment key="first" entryId="first" readOnly={false} />)
  );
  await changeComment("Draft for first");
  await act(async () =>
    root.render(
      <ArticleComment key="second" entryId="second" readOnly={false} />
    )
  );
  expect(commentField().value).toBe("second");
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "first",
    undefined,
    "Draft for first"
  );
  await act(async () => finish());
  expect(commentField().value).toBe("second");
});

it("shows the last saved article comment after a rejected edit", async () => {
  const comment = "Committed comment";
  mocks.readArticle.mockResolvedValue({
    id: "first",
    comment,
    annotations: [],
  });
  const failure = new Error("Comment write refused");
  mocks.saveComment.mockRejectedValueOnce(failure);
  await act(async () =>
    root.render(<ArticleComment entryId="first" readOnly={false} />)
  );
  await changeComment("Rejected edit");
  await act(async () => commentField().blur());
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "first",
    undefined,
    "Rejected edit"
  );
  expect(mocks.pushError).toHaveBeenCalledWith(failure);
  expect(commentField().value).toBe(comment);
});

it("keeps a newer draft while an earlier save is pending and commits it next", async () => {
  const id = "article";
  mocks.readArticle.mockResolvedValue({
    id,
    comment: "Original",
    annotations: [],
  });
  let finish!: () => void;
  mocks.saveComment
    .mockImplementationOnce(
      (_id, _annotationId, comment) =>
        new Promise((resolve) => {
          finish = () => resolve({ id, comment, annotations: [] });
        })
    )
    .mockImplementationOnce(async (_id, _annotationId, comment) => ({
      id,
      comment,
      annotations: [],
    }));
  await act(async () =>
    root.render(<ArticleComment entryId={id} readOnly={false} />)
  );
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

it("sends null when the comment is cleared, and shows none", async () => {
  mocks.readArticle.mockResolvedValue({
    id: "article",
    comment: "Original",
    annotations: [],
  });
  mocks.saveComment.mockImplementation(async (id, _annotationId, comment) => ({
    id,
    comment,
    annotations: [],
  }));
  await act(async () =>
    root.render(<ArticleComment entryId="article" readOnly={false} />)
  );
  await changeComment("");
  await act(async () => commentField().blur());
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "article",
    undefined,
    null
  );
  expect(commentField().value).toBe("");
});
