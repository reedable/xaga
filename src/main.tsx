import { getCurrentWindow } from "@tauri-apps/api/window";
import { createRoot } from "react-dom/client";
import ErrorSinkProvider from "./providers/ErrorSinkProvider";
import App from "./App";
import RemStyles from "./theme/RemStyles";
import type { CollectionFilter } from "./collectionFilter";
import "@reedable/lliwio-css/colors.css";
import "@reedable/lliwio-css/semanticColors.css";
import "./index.css";
import { PlatformContext, type IndexStatus } from "./platform/Platform";
import { isCaptureMode } from "./platform/captureMode";
import { AppearanceProvider } from "./providers/AppearanceProvider";
import { SettingsProvider } from "./providers/SettingsProvider";
import { EmbeddingStartupProvider } from "./providers/EmbeddingStartupProvider";
import { IndexStatusProvider } from "./providers/IndexStatusProvider";
import { decorate, logged } from "./utils/Decorator";
import Logger from "./utils/Logger";

const root = document.getElementById("root");
const captureTheme =
  new URLSearchParams(location.search).get("theme") === "dark"
    ? "dark"
    : "light";
const platform =
  import.meta.env.DEV && import.meta.env.MODE === "capture"
    ? new (await import("./platform/capture/MockPlatform")).MockPlatform(
        captureTheme
      )
    : new (await import("./platform/TauriPlatform")).TauriPlatform();
const entryPoint = isCaptureMode
  ? (new URLSearchParams(location.search).get("window") ?? "main")
  : getCurrentWindow().label;
if (isCaptureMode) {
  const scenario = new URLSearchParams(location.search).get("scenario");
  history.replaceState(
    null,
    "",
    `/?${new URLSearchParams({ ...(scenario ? { scenario } : {}), ...(entryPoint !== "main" ? { window: entryPoint } : {}) })}`
  );
  Object.assign(window, {
    xagaCapture: {
      reset: () => {
        void platform.setDocumentIndexing(true);
        location.reload();
      },
      setShowSidebar: (show: boolean) => platform.setShowSidebar(show),
      setXagaColors: (value: boolean) => platform.setXagaColors(value),
      // Stand in for the native View menu's Unread, Saved and All Items.
      selectCollectionFilterMenu: (value: CollectionFilter) => {
        if ("selectCollectionFilterMenu" in platform)
          platform.selectCollectionFilterMenu(value);
      },
      getCollectionFilterMenu: () =>
        "collectionFilterMenu" in platform
          ? platform.collectionFilterMenu
          : undefined,
      setIndexStatus: (status?: IndexStatus) => {
        if ("setIndexStatus" in platform) platform.setIndexStatus(status);
      },
      setIndexReadsFail: (fail: boolean) => {
        if ("setIndexReadsFail" in platform) platform.setIndexReadsFail(fail);
      },
      setLibraryReadOnly: (readOnly: boolean) => {
        if ("setLibraryReadOnly" in platform)
          platform.setLibraryReadOnly(readOnly);
      },
    },
    __XAGA_THEME_SETTING__: captureTheme,
  });
}

const logger = Logger.getLogger("history");

const _push = history.pushState.bind(history);
history.pushState = decorate(_push).with(logged, {
  logger,
  name: "pushState",
}) as typeof history.pushState;

const _replace = history.replaceState.bind(history);
history.replaceState = decorate(_replace).with(logged, {
  logger,
  name: "replaceState",
}) as typeof history.replaceState;

window.addEventListener("popstate", () =>
  logger.debug("popstate", location.pathname)
);

createRoot(root!).render(
  // <StrictMode>
  <RemStyles>
    <PlatformContext.Provider value={platform}>
      <ErrorSinkProvider subscribeErrors={platform.onError}>
        <SettingsProvider>
          <AppearanceProvider
            handleMenuActions={entryPoint !== "error-console"}
          >
            <EmbeddingStartupProvider>
              <IndexStatusProvider>
                <App entryPoint={entryPoint} />
              </IndexStatusProvider>
            </EmbeddingStartupProvider>
          </AppearanceProvider>
        </SettingsProvider>
      </ErrorSinkProvider>
    </PlatformContext.Provider>
  </RemStyles>
  // </StrictMode>
);
