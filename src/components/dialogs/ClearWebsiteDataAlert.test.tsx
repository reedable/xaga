import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ClearWebsiteDataAlert } from "./ClearWebsiteDataAlert";

const platform = vi.hoisted(() => ({ clearWebviewHistory: vi.fn() }));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const onClose = vi.fn();
let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(async () => {
  vi.clearAllMocks();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () =>
    root.render(<ClearWebsiteDataAlert open onClose={onClose} />)
  );
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const button = (id: string) =>
  document.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)!;

it("warns about the relaunch and stays open while clearing", async () => {
  expect(document.body.textContent).toContain("Xaga will relaunch");
  let finish = () => {};
  platform.clearWebviewHistory.mockReturnValue(
    new Promise<void>((resolve) => (finish = resolve))
  );
  await act(async () => button("confirm-clear-website-data").click());
  expect(button("confirm-clear-website-data").disabled).toBe(true);
  expect(button("cancel").disabled).toBe(true);
  expect(onClose).not.toHaveBeenCalled();
  await act(async () => finish());
  expect(onClose).toHaveBeenCalledOnce();
  expect(sink.pushError).not.toHaveBeenCalled();
});

it("reports website data that could not be cleared", async () => {
  const error = { code: "website-data:remains", message: "", detail: "" };
  platform.clearWebviewHistory.mockRejectedValue(error);
  await act(async () => button("confirm-clear-website-data").click());
  expect(sink.pushError).toHaveBeenCalledWith(error);
  expect(onClose).toHaveBeenCalledOnce();
});
