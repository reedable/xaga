import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import LibraryUpgradeControl from "./LibraryUpgradeControl";

const platform = vi.hoisted(() => ({
  getLibraryStatus: vi.fn(),
  isLibraryReadOnly: vi.fn().mockResolvedValue(false),
  continueLibraryReadOnly: vi.fn(),
  getLibraryUpgrade: vi.fn().mockResolvedValue({ state: "idle" }),
  onLibraryModeChanged: vi.fn().mockResolvedValue(() => {}),
  onLibrarySwitching: vi.fn().mockResolvedValue(() => {}),
  listCopiedLibraries: vi.fn(),
  setLibrary: vi.fn(),
}));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../../utils/isIos", () => ({ isIos: true }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let badge: HTMLSpanElement;

beforeEach(async () => {
  vi.clearAllMocks();
  platform.getLibraryStatus.mockResolvedValue({
    path: "/Documents/xaga",
    appVersion: "0.37",
    storedVersion: "0.37",
    pendingTarget: null,
    readOnlyCause: null,
    metadataError: null,
    openBlocked: false,
  });
  platform.listCopiedLibraries.mockResolvedValue([
    { name: "broken", isOpen: false, contents: "unsupported_library" },
    { name: "photos", isOpen: false, contents: "other" },
    { name: "sample", isOpen: false, contents: "library" },
    { name: "xaga", isOpen: true, contents: "library" },
    { name: "untitled", isOpen: false, contents: "empty" },
  ]);
  container = document.body.appendChild(document.createElement("div"));
  badge = document.body.appendChild(document.createElement("span"));
  root = createRoot(container);
  await act(async () =>
    root.render(<LibraryUpgradeControl badgeContainer={badge} />)
  );
  await act(async () => badge.querySelector("button")!.click());
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  badge.remove();
});

const openButtons = () =>
  [...document.querySelectorAll<HTMLButtonElement>("li button")].map(
    (button) => button
  );

it("lists every folder and offers to open libraries and empty folders", () => {
  expect(document.querySelectorAll("li")).toHaveLength(5);
  const buttons = openButtons();
  expect(buttons).toHaveLength(2);
  expect(buttons[0].getAttribute("aria-label")).toContain("sample");
  expect(buttons[1].getAttribute("aria-label")).toContain("untitled");
});

it("opens the chosen library once", async () => {
  platform.setLibrary.mockReturnValue(new Promise(() => {}));
  await act(async () => openButtons()[0].click());
  expect(platform.setLibrary).toHaveBeenCalledExactlyOnceWith("sample");
  expect(openButtons().every((button) => button.disabled)).toBe(true);
});

it("leaves the page to screen readers while a library opens", async () => {
  platform.setLibrary.mockReturnValue(new Promise(() => {}));
  expect(container.getAttribute("aria-hidden")).toBe("true");
  await act(async () => openButtons()[0].click());
  await vi.waitFor(() =>
    expect(container.getAttribute("aria-hidden")).toBeNull()
  );
});

it("says why a library did not open and lets the user try again", async () => {
  const message = "reason";
  platform.setLibrary.mockRejectedValue({
    code: "library:unsupported",
    message,
    detail: "",
  });
  await act(async () => openButtons()[0].click());
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    message
  );
  expect(openButtons()[0].disabled).toBe(false);
});

it("closes the dialog of a writable library without choosing read-only", async () => {
  const done = document.querySelector<HTMLButtonElement>(
    '[data-testid="continue-read-only"]'
  );
  await act(async () => done!.click());
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  );
  expect(platform.continueLibraryReadOnly).not.toHaveBeenCalled();
});
