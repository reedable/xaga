import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import HistoryNavigationMenu from "./HistoryNavigationMenu";
import type { HistoryDirection } from "../platform/Platform";

const mocks = vi.hoisted(() => ({
  router: {
    canGoBack: false,
    canGoForward: false,
    goBack: vi.fn(),
    goForward: vi.fn(),
  },
  platform: {
    setHistoryNavigation: vi.fn(),
    onHistoryNavigate: vi.fn(),
  },
  sink: { pushError: vi.fn() },
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../hooks/useRouter", () => ({ default: () => mocks.router }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let navigate: (direction: HistoryDirection) => void;
let unlisten: ReturnType<typeof vi.fn>;

async function render() {
  await act(async () => root.render(<HistoryNavigationMenu />));
}

beforeEach(() => {
  root = createRoot(document.createElement("div"));
  unlisten = vi.fn();
  Object.assign(mocks.router, { canGoBack: false, canGoForward: false });
  mocks.router.goBack.mockReset();
  mocks.router.goForward.mockReset();
  mocks.sink.pushError.mockReset();
  mocks.platform.setHistoryNavigation.mockReset().mockResolvedValue(undefined);
  mocks.platform.onHistoryNavigate
    .mockReset()
    .mockImplementation(async (callback) => {
      navigate = callback;
      return unlisten;
    });
});

afterEach(async () => {
  await act(async () => root.unmount());
});

it("reports the history directions the toolbar can take", async () => {
  await render();
  expect(mocks.platform.setHistoryNavigation).toHaveBeenLastCalledWith({
    canGoBack: false,
    canGoForward: false,
  });

  Object.assign(mocks.router, { canGoBack: true });
  await render();
  expect(mocks.platform.setHistoryNavigation).toHaveBeenLastCalledWith({
    canGoBack: true,
    canGoForward: false,
  });

  Object.assign(mocks.router, { canGoForward: true });
  await render();
  expect(mocks.platform.setHistoryNavigation).toHaveBeenLastCalledWith({
    canGoBack: true,
    canGoForward: true,
  });
});

it("moves one step through the toolbar history", async () => {
  Object.assign(mocks.router, { canGoBack: true, canGoForward: true });
  await render();

  act(() => navigate("back"));
  expect(mocks.router.goBack).toHaveBeenCalledTimes(1);
  expect(mocks.router.goForward).not.toHaveBeenCalled();

  act(() => navigate("forward"));
  expect(mocks.router.goForward).toHaveBeenCalledTimes(1);
  expect(mocks.router.goBack).toHaveBeenCalledTimes(1);
});

it("leaves the position unchanged at either end of the history", async () => {
  await render();

  act(() => navigate("back"));
  act(() => navigate("forward"));

  expect(mocks.router.goBack).not.toHaveBeenCalled();
  expect(mocks.router.goForward).not.toHaveBeenCalled();
});

it("stops listening when the main window layout unmounts", async () => {
  await render();
  await act(async () => root.unmount());
  expect(unlisten).toHaveBeenCalledTimes(1);
  root = createRoot(document.createElement("div"));
});
