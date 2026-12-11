import { act, useContext, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { EmbeddingStartupState } from "../platform/Platform";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { EmbeddingStartupStatusContext } from "./EmbeddingStartupContext";
import { EmbeddingStartupProvider } from "./EmbeddingStartupProvider";

const platform = vi.hoisted(() => ({
  embeddingStartupState: vi.fn(),
  onEmbeddingStartupChanged: vi.fn().mockResolvedValue(() => {}),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let observed: EmbeddingStartupState[];
let stateRenders = 0;
let root: ReturnType<typeof createRoot>;

function Capture() {
  useEffect(() => {
    stateRenders += 1;
  });
  const state = useEmbeddingStartupState();
  useEffect(() => {
    observed.push(state);
  }, [state]);
  return null;
}

beforeEach(() => {
  vi.clearAllMocks();
  observed = [];
  stateRenders = 0;
  root = createRoot(document.createElement("div"));
});

afterEach(async () => {
  await act(async () => root.unmount());
});

async function renderProvider() {
  await act(async () => {
    root.render(
      <EmbeddingStartupProvider>
        <Capture />
      </EmbeddingStartupProvider>
    );
  });
}

it("reports loading while initialization remains in progress", async () => {
  platform.embeddingStartupState.mockReturnValue(new Promise(() => {}));
  await renderProvider();
  expect(observed).toEqual(["loading"]);
});

it("reaches the available terminal state", async () => {
  platform.embeddingStartupState.mockResolvedValue({ state: "available" });
  await renderProvider();
  expect(observed).toEqual(["loading", "available"]);
});

it("reaches the unavailable terminal state", async () => {
  platform.embeddingStartupState.mockResolvedValue({ state: "unavailable" });
  await renderProvider();
  expect(observed).toEqual(["loading", "unavailable"]);
});

it("fails open to unavailable when the startup-state command fails", async () => {
  platform.embeddingStartupState.mockRejectedValue(new Error("IPC failed"));
  await renderProvider();
  expect(observed).toEqual(["loading", "unavailable"]);
});

it("observes the read-only choice through startup events without polling", async () => {
  let receive: (status: { state: EmbeddingStartupState }) => void = () => {};
  platform.onEmbeddingStartupChanged.mockImplementationOnce((callback) => {
    receive = callback;
    return Promise.resolve(() => {});
  });
  platform.embeddingStartupState.mockResolvedValue({
    state: "awaiting_library_choice",
  });
  await renderProvider();
  await act(async () => receive({ state: "initializing" }));
  await act(async () => receive({ state: "unavailable" }));
  expect(observed).toEqual([
    "loading",
    "awaiting_library_choice",
    "initializing",
    "unavailable",
  ]);
  expect(platform.embeddingStartupState).toHaveBeenCalledTimes(1);
});

it("does not replace a newer startup event with an in-flight snapshot", async () => {
  let receive: (status: { state: EmbeddingStartupState }) => void = () => {};
  let resolve: (status: { state: EmbeddingStartupState }) => void = () => {};
  platform.onEmbeddingStartupChanged.mockImplementationOnce((callback) => {
    receive = callback;
    return Promise.resolve(() => {});
  });
  platform.embeddingStartupState.mockReturnValue(
    new Promise((done) => {
      resolve = done;
    })
  );
  await renderProvider();
  await act(async () => receive({ state: "available" }));
  await act(async () => resolve({ state: "initializing" }));
  expect(observed).toEqual(["loading", "available"]);
});

it("delivers byte progress without rerendering availability-only consumers", async () => {
  let receive: (status: {
    state: "downloading";
    bytesReceived: number;
  }) => void = () => {};
  platform.onEmbeddingStartupChanged.mockImplementationOnce((callback) => {
    receive = callback;
    return Promise.resolve(() => {});
  });
  platform.embeddingStartupState.mockResolvedValue({
    state: "downloading",
    bytesReceived: 0,
  });
  const bytes: number[] = [];
  function Progress() {
    const status = useContext(EmbeddingStartupStatusContext);
    useEffect(() => {
      bytes.push(status.bytesReceived ?? 0);
    }, [status]);
    return null;
  }
  await act(async () =>
    root.render(
      <EmbeddingStartupProvider>
        <Capture />
        <Progress />
      </EmbeddingStartupProvider>
    )
  );
  const before = stateRenders;
  await act(async () => receive({ state: "downloading", bytesReceived: 4096 }));
  expect(bytes.at(-1)).toBe(4096);
  expect(stateRenders).toBe(before);
  expect(observed.at(-1)).toBe("downloading");
});
