import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { PlatformContext, type Platform } from "../platform/Platform";
import type { ErrorConsoleSnapshot } from "../errorConsole";
import ErrorConsole from "./ErrorConsole";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
afterEach(async () => {
  if (root) await act(async () => root.unmount());
  document.body.innerHTML = "";
});
const snapshot = (
  revision: number,
  selectedId: string | null = "one"
): ErrorConsoleSnapshot => ({
  revision,
  selectedId,
  groups: [
    {
      id: "one",
      code: "fixture:error",
      operation: "save",
      target: "article-fixture",
      message: "fixture-message",
      severity: "error",
      detail: "private diagnostic text",
      diagnosticId: "expired",
      feedFailure: null,
      count: revision,
      firstAt: 10,
      lastAt: 20,
      truncated: false,
    },
  ],
});
it("subscribes before reading, selects the retained group, and ignores stale reads", async () => {
  let changed = () => {};
  let resolveOld!: (value: ErrorConsoleSnapshot) => void;
  const stop = vi.fn();
  const read = vi
    .fn()
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveOld = resolve;
        })
    )
    .mockResolvedValue(snapshot(3));
  const platform = {
    onErrorConsoleChanged: vi.fn(async (callback: () => void) => {
      changed = callback;
      return stop;
    }),
    readErrorConsole: read,
  } as unknown as Platform;
  root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () =>
    root.render(
      <PlatformContext.Provider value={platform}>
        <ErrorConsole />
      </PlatformContext.Provider>
    )
  );
  await act(async () => changed());
  const group = document.querySelector('[data-error-group="one"]')!;
  expect(group.textContent).toContain("article-fixture");
  expect(group.querySelector('[data-testid="error-count"]')?.textContent).toBe(
    "3"
  );
  expect(document.activeElement).toBe(group);
  expect(document.body.textContent).not.toContain("private diagnostic text");
  await act(async () => resolveOld(snapshot(1, null)));
  expect(group.querySelector('[data-testid="error-count"]')?.textContent).toBe(
    "3"
  );
  await act(async () => root.unmount());
  expect(stop).toHaveBeenCalledOnce();
});
it("revisits expired diagnostics and copies retained technical text without displaying it", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText },
  });
  const diagnostic = vi.fn().mockResolvedValue(null);
  const platform = {
    onErrorConsoleChanged: vi.fn(async () => () => {}),
    readErrorConsole: vi.fn(async () => snapshot(1)),
    getArticleDiagnostic: diagnostic,
  } as unknown as Platform;
  root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () =>
    root.render(
      <PlatformContext.Provider value={platform}>
        <ErrorConsole />
      </PlatformContext.Provider>
    )
  );
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>(
        '[data-testid="copy-error-diagnostics"]'
      )!
      .click()
  );
  expect(JSON.parse(writeText.mock.calls[0][0]).detail).toBe(
    "private diagnostic text"
  );
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>(
        '[data-testid="retained-error-details"]'
      )!
      .click()
  );
  expect(diagnostic).toHaveBeenCalledWith("expired");
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  expect(
    document
      .querySelector('[role="dialog"] button[data-testid="copy-diagnostics"]')
      ?.hasAttribute("disabled")
  ).toBe(true);
  expect(document.body.textContent).not.toContain("private diagnostic text");
});
