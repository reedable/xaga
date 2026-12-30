import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SettingsProvider } from "../providers/SettingsProvider";
import { ClearWebsiteDataAlert } from "./dialogs/ClearWebsiteDataAlert";
import { FetchSettingsProvider } from "./settings/FetchSettingsProvider";
import { PrivacySettings } from "./settings/PrivacySettings";
import { SettingsSaveProvider } from "./settings/SettingsSaveProvider";

const platform = vi.hoisted(() => ({
  clearWebviewHistory: vi.fn(),
  getAllowedDomains: vi.fn().mockResolvedValue(["example.com"]),
  setAllowedDomains: vi.fn().mockResolvedValue(undefined),
  getFetchSettings: vi.fn().mockResolvedValue({
    refererAllowed: false,
    gzipAllowed: false,
    httpAllowed: false,
    connectNonstandardPortsAllowed: false,
    maxRedirects: "3",
    loaderTimeoutSecs: "10",
    feedTimeoutSecs: "10",
    feedMaxBodyBytes: "10485760",
    easyPrivacyRefreshDays: "4",
  }),
  getLibrary: vi.fn().mockResolvedValue("library"),
  getRefreshOnStartup: vi.fn().mockResolvedValue(false),
  getInlinePdfReader: vi.fn().mockResolvedValue(false),
  onWindowCloseRequested: vi.fn().mockResolvedValue(() => {}),
  onOpenLibrary: vi.fn().mockResolvedValue(() => {}),
  onRefreshOnStartupChanged: vi.fn().mockResolvedValue(() => {}),
  onInlinePdfReaderChanged: vi.fn().mockResolvedValue(() => {}),
  getPublisherJavascriptAllowed: vi.fn().mockResolvedValue(false),
  getIndexedDbAllowed: vi.fn().mockResolvedValue(false),
  getPersistMainWindowView: vi.fn().mockResolvedValue(false),
  getEasyPrivacyEnabled: vi.fn().mockResolvedValue(true),
  getRemoteImagesAllowed: vi.fn().mockResolvedValue(false),
  getLoadRemoteImage: vi.fn().mockResolvedValue(false),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  vi.clearAllMocks();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const render = (children: ReactNode) => act(async () => root.render(children));
const dialog = () => document.querySelector('[role="dialog"]');
const dialogButton = (name: string) =>
  [...(dialog()?.querySelectorAll("button") ?? [])].find(
    ({ textContent }) => textContent === name
  );

it("says what Clear Website Data deletes and what stays", async () => {
  await render(<ClearWebsiteDataAlert open onClose={() => {}} />);
  const text = document.body.textContent;
  expect(text).toContain(
    "Cookies and other data from every website you visited in Xaga will be deleted, including the websites in Keep website sessions."
  );
  expect(text).toContain("Those websites will stay in that list");
  expect(text).toContain("Your library and Xaga’s settings will stay.");
});

it("asks before it removes a website and deletes its data", async () => {
  await render(
    <SettingsProvider>
      <SettingsSaveProvider>
        <FetchSettingsProvider>
          <PrivacySettings />
        </FetchSettingsProvider>
      </SettingsSaveProvider>
    </SettingsProvider>
  );
  const remove = () =>
    container.querySelector<HTMLButtonElement>(
      '[title^="Remove example.com"] button, button[title^="Remove example.com"], button[aria-label^="Remove example.com"]'
    )!;
  await act(async () => remove().click());
  expect(platform.setAllowedDomains).not.toHaveBeenCalled();
  expect(dialog()?.textContent).toContain(
    "Its cookies and site data will be deleted"
  );
  await act(async () => dialogButton("Cancel")!.click());
  expect(platform.setAllowedDomains).not.toHaveBeenCalled();

  await act(async () => remove().click());
  await act(async () => dialogButton("Remove Website")!.click());
  expect(platform.setAllowedDomains).toHaveBeenCalledWith([]);
});
