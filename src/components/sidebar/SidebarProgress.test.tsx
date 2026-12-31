import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type {
  EmbeddingStartupStatus,
  RebuildState,
} from "../../platform/Platform";
import { EmbeddingStartupStatusContext } from "../../providers/EmbeddingStartupContext";
import { SidebarProgress } from "./SidebarProgress";

const mocks = vi.hoisted(() => ({ rebuild: { state: "idle" } as unknown }));
vi.mock("../../hooks/useIndexRebuild", () => ({
  useIndexRebuild: () => mocks.rebuild,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const render = (
  rebuild: RebuildState,
  model: EmbeddingStartupStatus,
  checkingList: boolean
) => {
  mocks.rebuild = rebuild;
  return act(async () =>
    root.render(
      <EmbeddingStartupStatusContext.Provider value={model}>
        <SidebarProgress checkingList={checkingList} />
      </EmbeddingStartupStatusContext.Provider>
    )
  );
};
const shown = () =>
  [...container.querySelectorAll<HTMLElement>('[role="status"]')].map(
    (status) => status.dataset.testid
  );

it("shows one thing at a time: a rebuild, the search model, then the list", async () => {
  await render(
    { state: "rows", done: 1, total: 2 },
    { state: "initializing" },
    true
  );
  expect(shown()).toEqual(["index-rebuild-notice"]);
  await render({ state: "idle" }, { state: "initializing" }, true);
  expect(shown()).toEqual(["model-setup-status"]);
  await render({ state: "idle" }, { state: "available" }, true);
  expect(shown()).toEqual(["list-update-status"]);
  await render({ state: "idle" }, { state: "available" }, false);
  expect(shown()).toEqual([]);
});

it("leaves problems with the search model to its notification", async () => {
  for (const state of ["missing", "download_failed", "unavailable"] as const) {
    await render({ state: "idle" }, { state }, false);
    expect(shown()).toEqual([]);
  }
});

it("does not announce the number of bytes", async () => {
  await render(
    { state: "idle" },
    {
      state: "downloading",
      filename: "model.onnx",
      bytesReceived: 4096,
      totalBytes: 8192,
    },
    false
  );
  const bytes = container.querySelector(
    '[data-testid="model-transfer-progress"]'
  )!;
  expect(bytes.textContent).toContain((4096).toLocaleString());
  expect(bytes.getAttribute("aria-live")).toBe("off");
});
