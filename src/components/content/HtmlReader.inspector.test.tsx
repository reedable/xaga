import { act, useState } from "react";
import { flushSync } from "react-dom";
import { Drawer } from "@mui/material";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { HtmlReader } from "./HtmlReader";
import {
  HIGHLIGHT_CLICKED,
  SELECTION_MADE,
  SET_ACCENT,
} from "../../text/buildEntryHtml";
import type { Annotation } from "../../types";

const mocks = vi.hoisted(() => ({
  save: vi.fn(),
  saveComment: vi.fn(),
  open: vi.fn(),
  remove: vi.fn(),
  pushError: vi.fn(),
  readOnly: false,
  systemAccent: null as string | null,
  removed: undefined as undefined | ((id: string) => void),
  replaced: undefined as
    | undefined
    | ((event: {
        oldId: string;
        entity: { id: string; color: string };
      }) => void),
}));
const events = {
  onAnnotationReplaced: (callback: typeof mocks.replaced) => {
    mocks.replaced = callback;
    return () => {};
  },
  onFind: () => () => {},
  onAnnotationDeleted: (callback: (id: string) => void) => {
    mocks.removed = callback;
    return () => {};
  },
};
const platform = { setArticleComment: mocks.saveComment };
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
const sink = { pushError: mocks.pushError };
vi.mock("../../hooks/useEvents", () => ({ useEvents: () => events }));
vi.mock("../../hooks/useAppearance", () => ({
  useAppearance: () => ({
    themeMode: "light",
    systemAccent: mocks.systemAccent,
  }),
}));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
URL.createObjectURL = vi.fn(() => "about:blank");
URL.revokeObjectURL = vi.fn();
const annotation = {
  __kind: "annotation",
  id: "annotation",
  reference: "article",
  color: "blue",
  text: ["Passage"],
  occurrence: [0],
  comment: "Saved comment",
  title: "Passage",
  createdAt: "2026-01-01",
} satisfies Annotation;
let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
const button = (label: string) =>
  container.querySelector<HTMLButtonElement>(
    `button[data-testid="${label}"], button[data-color="${label}"]`
  )!;
async function message(data: object) {
  await act(async () =>
    window.dispatchEvent(
      new MessageEvent("message", {
        source: container.querySelector("iframe")!.contentWindow,
        data,
      })
    )
  );
}
beforeEach(async () => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  mocks.systemAccent = null;
  mocks.save.mockResolvedValue(undefined);
  mocks.saveComment.mockImplementation(async (_entry, _id, content) => ({
    annotations: [{ ...annotation, content }],
  }));
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () =>
    root.render(
      <HtmlReader
        html="<p>Passage</p>"
        entryId="article"
        annotations={[annotation]}
        onSaveAnnotation={mocks.save}
        onDeleteAnnotation={mocks.remove}
        onOpenInspector={mocks.open}
      />
    )
  );
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});
it("sends the system accent when it changes and when a document loads", async () => {
  const frame = container.querySelector("iframe")!;
  const post = vi.spyOn(frame.contentWindow!, "postMessage");
  mocks.systemAccent = "#953d96";
  const message = { type: SET_ACCENT, accent: "#953d96" };
  await act(async () =>
    root.render(<HtmlReader html="<p>Passage</p>" entryId="article" />)
  );
  expect(post).toHaveBeenCalledWith(message, "*");

  post.mockClear();
  await act(async () => frame.dispatchEvent(new Event("load")));
  expect(post).toHaveBeenCalledWith(message, "*");
});

async function highlight() {
  await message({
    type: HIGHLIGHT_CLICKED,
    annotationId: "annotation",
    rect: { left: 0, top: 0, height: 10, width: 20 },
  });
}
async function editComment(value: string) {
  const field = container.querySelector("textarea")!;
  await act(async () => {
    field.focus();
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value"
    )!.set!.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

it("saves an edited comment before handing its Annotation to the Inspector", async () => {
  let finish!: () => void;
  mocks.saveComment.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = () =>
          resolve({ annotations: [{ ...annotation, content: "Edited" }] });
      })
  );
  await highlight();
  await editComment("Edited");
  await act(async () => button("annotation-details").click());
  expect(mocks.open).not.toHaveBeenCalled();
  expect(mocks.saveComment).toHaveBeenCalledExactlyOnceWith(
    "article",
    "annotation",
    "Edited"
  );
  expect(mocks.save).not.toHaveBeenCalled();
  await act(async () => finish());
  expect(mocks.open).toHaveBeenCalledWith(
    { id: "annotation", reference: "article" },
    expect.any(HTMLButtonElement)
  );
});

it("restores the saved comment after a failed save and leaves the Inspector closed", async () => {
  const error = new Error("write failed");
  mocks.saveComment.mockRejectedValueOnce(error);
  await highlight();
  await editComment("Rejected");
  await act(async () => button("annotation-details").click());
  expect(mocks.pushError).toHaveBeenCalledWith(error);
  expect(mocks.open).not.toHaveBeenCalled();
  expect(container.querySelector("textarea")?.value).toBe(annotation.comment);
});
it("offers inspection only after a fresh selection has a color", async () => {
  await message({
    type: SELECTION_MADE,
    texts: ["Passage"],
    occurrences: [0],
    rect: { left: 0, top: 0, height: 10, width: 20 },
  });
  expect(button("annotation-details")).toBeNull();
  await act(async () => button("blue").click());
  const id = mocks.save.mock.calls[0][0].id;
  await act(async () => button("annotation-details").click());
  expect(mocks.open).toHaveBeenCalledWith(
    { id, reference: "article" },
    expect.any(HTMLButtonElement)
  );
});
it("inspects an existing Annotation read-only without saving it", async () => {
  mocks.readOnly = true;
  await highlight();
  await act(async () => button("annotation-details").click());
  expect(mocks.save).not.toHaveBeenCalled();
  expect(mocks.open).toHaveBeenCalledWith(
    {
      id: "annotation",
      reference: "article",
    },
    expect.any(HTMLButtonElement)
  );
});

it("keeps the tooltip through drawer interaction and resumes dismissal after closing", async () => {
  await highlight();
  const opener = button("annotation-details");
  await act(async () => opener.click());
  const render = (inspectedAnnotationId?: string) =>
    root.render(
      <HtmlReader
        html="<p>Passage</p>"
        entryId="article"
        annotations={[annotation]}
        onSaveAnnotation={mocks.save}
        onDeleteAnnotation={mocks.remove}
        onOpenInspector={mocks.open}
        inspectedAnnotationId={inspectedAnnotationId}
      />
    );
  await act(async () => render("annotation"));
  expect(button("annotation-details")).toBe(opener);
  const outside = document.createElement("button");
  document.body.append(outside);
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 1));
    outside.click();
    window.dispatchEvent(new Event("blur"));
  });
  expect(button("annotation-details")).toBe(opener);
  expect(opener.closest("[inert]")).not.toBeNull();
  await act(async () => render());
  expect(opener.closest("[inert]")).toBeNull();
  await act(async () => outside.click());
  expect(button("annotation-details")).toBeNull();
  outside.remove();
});
it("removes the retained tooltip when its Annotation is deleted", async () => {
  await highlight();
  await act(async () => button("annotation-details").click());
  const saves = mocks.save.mock.calls.length;
  await act(async () => mocks.removed!("annotation"));
  expect(button("annotation-details")).toBeNull();
  expect(mocks.save).toHaveBeenCalledTimes(saves);
});

it("follows replacement identity in the retained tooltip", async () => {
  await highlight();
  await act(async () =>
    mocks.replaced!({
      oldId: "annotation",
      entity: { id: "recolored", color: "red" },
    })
  );
  await act(async () => button("annotation-details").click());
  expect(mocks.open).toHaveBeenLastCalledWith(
    { id: "recolored", reference: "article" },
    expect.any(HTMLButtonElement)
  );
});

it.each(["Close", "backdrop", "Escape"])(
  "preserves the tooltip when the drawer closes via %s",
  async (method) => {
    function Host() {
      const [open, setOpen] = useState(false);
      const close = () => flushSync(() => setOpen(false));
      return (
        <>
          <HtmlReader
            html="<p>Passage</p>"
            entryId="article"
            annotations={[annotation]}
            onSaveAnnotation={mocks.save}
            onOpenInspector={() => setOpen(true)}
            inspectedAnnotationId={open ? "annotation" : undefined}
          />
          <Drawer
            data-inspector-drawer
            open={open}
            onClose={close}
            transitionDuration={0}
          >
            <button
              data-testid="close"
              aria-label="Close test drawer"
              onClick={close}
            >
              Close
            </button>
          </Drawer>
        </>
      );
    }
    await act(async () => root.render(<Host />));
    await highlight();
    const opener = button("annotation-details");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 1));
      opener.click();
    });
    const close = document.querySelector<HTMLElement>(
      method === "Close"
        ? '[aria-label="Close test drawer"]'
        : ".MuiBackdrop-root"
    )!;
    await act(async () => {
      if (method === "Escape")
        document.activeElement!.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
        );
      else close.click();
    });
    expect(button("annotation-details")).toBe(opener);
    expect(opener.closest("[inert]")).toBeNull();
  }
);

it("keeps annotation inspection available in read-only mode without offering changes", async () => {
  mocks.readOnly = true;
  await highlight();
  expect(container.querySelector("textarea")?.readOnly).toBe(true);
  expect(container.querySelector("textarea")?.readOnly).toBe(true);
  expect(button("delete-marking").disabled).toBe(true);
  expect(button("blue").disabled).toBe(true);
  await act(async () => button("annotation-details").click());
  expect(mocks.open).toHaveBeenCalled();
  expect(mocks.save).not.toHaveBeenCalled();
  expect(mocks.remove).not.toHaveBeenCalled();
});

it("reports a refused annotation removal without hiding the saved highlight", async () => {
  const error = {
    code: "library:read-only",
    message: "This library is read-only.",
    detail: "fixture",
  };
  mocks.remove.mockRejectedValueOnce(error);
  await highlight();
  const frame = container.querySelector("iframe")!;
  const post = vi.spyOn(frame.contentWindow!, "postMessage");
  await act(async () => button("delete-marking").click());
  const confirm = Array.from(container.querySelectorAll("button")).find(
    (control) =>
      control.getAttribute("data-testid") === "confirm-delete-marking"
  )!;
  await act(async () => confirm.click());
  expect(mocks.pushError).toHaveBeenCalledWith(error);
  expect(post).not.toHaveBeenCalledWith(
    expect.objectContaining({ type: "remove-highlight" }),
    "*"
  );
  expect(button("annotation-details")).not.toBeNull();
});
