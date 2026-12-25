import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RebuildState } from "../../platform/Platform";
import { IndexRebuildSetting } from "./IndexRebuildSetting";

const mocks = vi.hoisted(() => ({
  readOnly: false,
  startup: "available",
  pushError: vi.fn(),
  platform: {
    getIndexRebuild: vi.fn(),
    estimateIndexRebuild: vi.fn(),
    rebuildIndex: vi.fn(),
    onIndexRebuildChanged: vi.fn(),
  },
}));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => mocks.platform,
}));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: mocks.pushError }),
}));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => mocks.startup,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let announce: (rebuild: RebuildState) => void;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  mocks.startup = "available";
  mocks.platform.getIndexRebuild.mockResolvedValue({ state: "idle" });
  mocks.platform.estimateIndexRebuild.mockResolvedValue({
    records: 12000,
    rowSeconds: 24,
    vectorSeconds: 960,
  });
  mocks.platform.rebuildIndex.mockResolvedValue(undefined);
  mocks.platform.onIndexRebuildChanged.mockImplementation((callback) => {
    announce = callback;
    return Promise.resolve(() => {});
  });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const render = () => act(async () => root.render(<IndexRebuildSetting />));
const button = (id: string) =>
  document.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)!;
const click = (id: string) => act(async () => button(id).click());

it("warns with the time of each stage and rebuilds only when confirmed", async () => {
  await render();
  await click("rebuild-index");
  expect(mocks.platform.rebuildIndex).not.toHaveBeenCalled();
  const stages = [
    ...document.querySelectorAll('[data-testid="index-rebuild-estimate"] li'),
  ].map((stage) => stage.textContent);
  expect(stages).toHaveLength(2);
  expect(stages[0]).toContain("less than a minute");
  expect(stages[1]).toContain("about 20 minutes");

  await click("confirm-rebuild-index");
  expect(mocks.platform.rebuildIndex).toHaveBeenCalledOnce();
});

it("offers a rebuild when the index could not be opened", async () => {
  mocks.startup = "unavailable";
  await render();
  expect(button("rebuild-index").disabled).toBe(false);
});

it.each([
  ["read-only", () => (mocks.readOnly = true)],
  ["indexing off", () => (mocks.startup = "disabled")],
  [
    "already rebuilding",
    () =>
      mocks.platform.getIndexRebuild.mockResolvedValue({ state: "preparing" }),
  ],
])("does not offer a rebuild while %s", async (_, arrange) => {
  arrange();
  await render();
  expect(button("rebuild-index").disabled).toBe(true);
});

it("shows how much remains, then a failure that can be tried again", async () => {
  await render();
  await act(async () =>
    announce({ state: "vectors", done: 1500, total: 12000 })
  );
  const progress = button("index-rebuild-progress");
  expect(progress.dataset.state).toBe("vectors");
  expect(progress.textContent).toContain(
    `${(1500).toLocaleString()} of ${(12000).toLocaleString()}`
  );
  expect(button("rebuild-index").disabled).toBe(true);

  await act(async () => announce({ state: "failed" }));
  expect(container.querySelector("[data-error]")).not.toBeNull();
  await click("rebuild-index");
  await click("confirm-rebuild-index");
  expect(mocks.platform.rebuildIndex).toHaveBeenCalledOnce();
});

it("reports a refused rebuild", async () => {
  const error = { code: "index:busy", message: "Busy", detail: "" };
  mocks.platform.rebuildIndex.mockRejectedValueOnce(error);
  await render();
  await click("rebuild-index");
  await click("confirm-rebuild-index");
  expect(mocks.pushError).toHaveBeenCalledWith(error);
  expect(button("rebuild-index").disabled).toBe(false);
});
