import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { IndexStatus } from "../platform/Platform";
import { useIndexStatus } from "./IndexStatusContext";
import { IndexStatusProvider } from "./IndexStatusProvider";

const platform = vi.hoisted(() => ({
  getIndexStatus: vi.fn(),
  onIndexStatusChanged: vi.fn(),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
let announce: (status: IndexStatus) => void;
const stop = vi.fn();

function Show() {
  return useIndexStatus()?.state ?? "unread";
}
const render = () =>
  act(async () =>
    root.render(
      <IndexStatusProvider>
        <Show />
      </IndexStatusProvider>
    )
  );

beforeEach(() => {
  vi.clearAllMocks();
  platform.onIndexStatusChanged.mockImplementation(async (callback) => {
    announce = callback;
    return stop;
  });
  container = document.createElement("div");
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("reads the status and then follows its changes", async () => {
  platform.getIndexStatus.mockResolvedValue({ state: "preparing" });
  await render();
  expect(container.textContent).toBe("preparing");
  await act(async () => announce({ state: "ready", missing: "rows" }));
  expect(container.textContent).toBe("ready");
  await act(async () => root.render(null));
  expect(stop).toHaveBeenCalledOnce();
});

it("keeps a change that arrives before the first read ends", async () => {
  let resolve!: (status: IndexStatus) => void;
  platform.getIndexStatus.mockReturnValue(
    new Promise<IndexStatus>((done) => (resolve = done))
  );
  await render();
  expect(container.textContent).toBe("unread");
  await act(async () => announce({ state: "not_built" }));
  await act(async () => resolve({ state: "preparing" }));
  expect(container.textContent).toBe("not_built");
});

it("does not report an index as usable when its status cannot be read", async () => {
  platform.getIndexStatus.mockRejectedValue(new Error("unavailable"));
  await render();
  expect(container.textContent).toBe("failed");
});
