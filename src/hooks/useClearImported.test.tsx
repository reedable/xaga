import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { onImportedCleared } from "../events/imported";
import { useClearImported } from "./useClearImported";

const platform = vi.hoisted(() => ({
  listImportedEntries: vi.fn(),
  clearImported: vi.fn(),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

function Harness({ listed }: { listed: string[] }) {
  const { prepare, dialog } = useClearImported({
    readOnly: false,
    listIds: () => listed,
  });
  return (
    <>
      <button id="ask" onClick={() => void prepare()} />
      {dialog}
    </>
  );
}

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  vi.clearAllMocks();
  platform.listImportedEntries.mockResolvedValue(
    ["a", "b", "c"].map((id) => ({ entry: { id }, importedAt: "" }))
  );
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const ask = async (listed: string[]) => {
  await act(async () => root.render(<Harness listed={listed} />));
  await act(async () => container.querySelector("button")!.click());
};
const confirm = () =>
  document.querySelector<HTMLButtonElement>(
    '[data-testid="confirm-clear-imported"]'
  )!;

it("reports an article that could not be saved and announces the others", async () => {
  const failure = { code: "entry:io", message: "", detail: "", target: "a" };
  platform.clearImported.mockResolvedValue([failure]);
  const cleared = vi.fn();
  const stop = onImportedCleared(cleared);
  // The list can still show an article that Imported no longer has.
  await ask(["a", "b", "trashed"]);
  await act(async () => confirm().click());
  stop();
  expect(platform.clearImported).toHaveBeenCalledWith(["a", "b"]);
  expect(cleared).toHaveBeenCalledWith(["b"]);
  expect(sink.pushError).toHaveBeenCalledWith(failure);
});

it("clears nothing when the filter lists nothing", async () => {
  await ask([]);
  expect(document.body.textContent).toContain(
    "No imported articles match the current filter."
  );
  expect(confirm().disabled).toBe(true);
});
