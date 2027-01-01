import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  PlatformContext,
  type LibraryStatus,
  type Platform,
} from "../../platform/Platform";
import LibraryUpgradeControl from "./LibraryUpgradeControl";

const switchLibrary = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("../../hooks/useSettings", () => ({
  useSettings: () => ({ switchLibrary }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
vi.stubGlobal("matchMedia", () => ({
  matches: false,
  addEventListener: () => {},
  removeEventListener: () => {},
}));

// What the app reports for a library folder that is no longer there.
const missing: LibraryStatus = {
  path: "/Users/reader/Documents/moved-library",
  appVersion: "0.37",
  storedVersion: null,
  pendingTarget: null,
  readOnlyCause: "missing",
  metadataError: null,
  openBlocked: true,
};

let root: ReturnType<typeof createRoot>;
const quitApp = vi.fn(async () => {});

beforeEach(async () => {
  vi.clearAllMocks();
  const platform = {
    getLibraryStatus: async () => missing,
    getLibraryUpgrade: async () => ({ state: "idle" }),
    onLibraryModeChanged: async () => () => {},
    quitApp,
  } as unknown as Platform;
  root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () =>
    root.render(
      <PlatformContext.Provider value={platform}>
        <LibraryUpgradeControl badgeContainer={null} />
      </PlatformContext.Provider>
    )
  );
});

afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});

const button = (name: string) =>
  [...document.querySelectorAll("button")].find(
    (candidate) => candidate.textContent === name
  );

it("offers to switch library when the library cannot open", async () => {
  expect(button("Switch Library")).toBeDefined();
  await act(async () => button("Switch Library")!.click());
  expect(switchLibrary).toHaveBeenCalledOnce();
  // Canceling the folder picker changes nothing, so the message stays.
  expect(button("Switch Library")).toBeDefined();
});

it("names the folder that Xaga looked for", () => {
  expect(document.body.textContent).toContain(missing.path);
});

it("still offers Quit, and no read-only start", async () => {
  expect(button("Continue Read-Only")).toBeUndefined();
  await act(async () => button("Quit")!.click());
  expect(quitApp).toHaveBeenCalledOnce();
});
