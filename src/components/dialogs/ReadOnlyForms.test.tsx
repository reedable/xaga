import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import EditFeedDialog from "./EditFeedDialog";
import EditTopicDialog from "./EditTopicDialog";
const mocks = vi.hoisted(() => ({ readOnly: false, pushError: vi.fn() }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: mocks.pushError }),
}));
vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => ({ tree: [], setFavorite: vi.fn() }),
}));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => ({ searchSimilarTopics: vi.fn() }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
afterEach(async () => {
  await act(() => root.unmount());
  vi.clearAllMocks();
});
it.each(["Feed", "Topic"])(
  "disables %s writes but allows closing and inspection",
  async (kind) => {
    mocks.readOnly = true;
    const close = vi.fn();
    const save = vi.fn();
    root = createRoot(document.createElement("div"));
    await act(() =>
      root.render(
        kind === "Feed" ? (
          <EditFeedDialog
            open
            feed={
              {
                id: "feed",
                title: "Notes",
                url: "https://example.org",
              } as never
            }
            onUpdateSettings={save}
            onSaved={vi.fn()}
            onAdd={save}
            onDelete={save}
            onClose={close}
          />
        ) : (
          <EditTopicDialog
            open
            onOpenTopic={vi.fn()}
            onSaved={vi.fn()}
            topic={{ id: "topic", title: "Notes" } as never}
            onSave={save}
            onDelete={save}
            onClose={close}
          />
        )
      )
    );
    expect(document.querySelector('[role="status"]')).not.toBeNull();
    const buttons = Array.from(document.querySelectorAll("button"));
    expect(
      buttons.find((b) => b.getAttribute("data-testid") === "save")?.disabled
    ).toBe(true);
    expect(
      buttons.find((b) => b.getAttribute("data-testid") === "delete")?.disabled
    ).toBe(true);
    await act(() =>
      buttons.find((b) => b.getAttribute("data-testid") === "cancel")!.click()
    );
    expect(close).toHaveBeenCalledOnce();
    expect(save).not.toHaveBeenCalled();
  }
);
it.each(["Feed", "Topic"])(
  "keeps a refused %s save open and reports it",
  async (kind) => {
    mocks.readOnly = false;
    const close = vi.fn();
    const error = {
      code: "library:read-only",
      message: "This library is read-only.",
      detail: "fixture",
    };
    const save = vi.fn().mockRejectedValue(error);
    root = createRoot(document.createElement("div"));
    await act(() =>
      root.render(
        kind === "Feed" ? (
          <EditFeedDialog
            open
            feed={
              {
                id: "feed",
                title: "Notes",
                url: "https://example.org",
              } as never
            }
            onUpdateSettings={save}
            onSaved={vi.fn()}
            onAdd={save}
            onDelete={save}
            onClose={close}
          />
        ) : (
          <EditTopicDialog
            open
            onOpenTopic={vi.fn()}
            onSaved={vi.fn()}
            topic={{ id: "topic", title: "Notes" } as never}
            onSave={save}
            onDelete={save}
            onClose={close}
          />
        )
      )
    );
    if (kind === "Feed") {
      await act(async () => {
        const input = document.querySelector("input[required]")!;
        Object.getOwnPropertyDescriptor(
          HTMLInputElement.prototype,
          "value"
        )!.set!.call(input, "Revised notes");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
    }
    await act(async () => {
      document
        .querySelector("form")!
        .dispatchEvent(
          new Event("submit", { bubbles: true, cancelable: true })
        );
    });
    expect(mocks.pushError).toHaveBeenCalledWith(error);
    expect(close).not.toHaveBeenCalled();
  }
);
