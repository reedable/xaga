import { Dialog } from "@mui/material";
import { Button } from "./components/controls/Button";
import ErrorConsole from "./components/ErrorConsole";
import LibraryUpgradeControl from "./components/sidebar/LibraryUpgradeControl";
import { CollectionFilterProvider } from "./providers/CollectionFilterProvider";
import { useEffect, useState } from "react";
import { NavigationProvider } from "./providers/NavigationProvider";
import { HistoryNavigationProvider } from "./providers/HistoryNavigationProvider";
import {
  BrowserRouter,
  MemoryRouter,
  Navigate,
  Route,
  Routes,
} from "react-router-dom";
import { isCaptureMode } from "./platform/captureMode";
import { CaptureReady } from "./platform/capture/CaptureReady";
import css from "./App.module.css";
import { AppLayout } from "./AppLayout";
import { ModelDownloadControl } from "./components/ModelDownloadControl";
import { Settings } from "./components/settings/Settings";
import { IndexRebuildNotice } from "./components/IndexRebuildNotice";
import { useEmbeddingStartupState } from "./hooks/useEmbeddingStartupState";
import { useSettings } from "./hooks/useSettings";
import { usePlatform } from "./platform/Platform";
import { ExpandedListProvider } from "./providers/ExpandedListProvider";
import { AllEntitiesCountsProvider } from "./providers/AllEntitiesCountsProvider";
import SmartFoldersProvider from "./providers/SmartFoldersProvider";
import FavoritesProvider from "./providers/FavoritesProvider";
import FeedsProvider from "./providers/FeedsProvider";
import { TopicsProvider } from "./providers/TopicsProvider";
import { TagsProvider } from "./providers/TagsProvider";
import { HistoryCountsProvider } from "./providers/HistoryCountsProvider";
import { TagCountsProvider } from "./providers/TagCountsProvider";
import { LibraryMatchesProvider } from "./providers/LibraryMatchesProvider";
import { SitesProvider } from "./providers/SitesProvider";

export default function App({ entryPoint }: { entryPoint: string }) {
  const platform = usePlatform();
  const [captureConsole, setCaptureConsole] = useState(false);
  useEffect(() => {
    if (!isCaptureMode) return;
    const open = () => setCaptureConsole(true);
    window.addEventListener("capture:open-error-console", open);
    return () => window.removeEventListener("capture:open-error-console", open);
  }, []);
  const { library } = useSettings();
  const embeddingStartupState = useEmbeddingStartupState();
  const [libraryBadgeContainer, setLibraryBadgeContainer] =
    useState<HTMLSpanElement | null>(null);
  const startupReady =
    embeddingStartupState !== "loading" &&
    embeddingStartupState !== "awaiting_library_choice" &&
    !embeddingStartupState.startsWith("invalid_");
  const [shuttingDown, setShuttingDown] = useState(false);

  useEffect(() => {
    if (entryPoint !== "main") return;
    const name = library ? library.split("/").pop() || "Xaga" : null;
    const title = name ? `Xaga — ${name}` : "Xaga";
    platform.setWindowTitle(title);
  }, [library, platform, entryPoint]);

  useEffect(() => {
    const unlisten = platform.onShutdown(() => setShuttingDown(true));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [platform]);

  return (
    <>
      {shuttingDown && (
        <div className={css.ShutdownOverlay}>Saving data, please wait…</div>
      )}

      {captureConsole && (
        <Dialog
          open
          fullScreen
          transitionDuration={0}
          slotProps={{
            backdrop: { transitionDuration: 0 },
            paper: { className: css.ErrorConsolePaper },
          }}
          onClose={() => setCaptureConsole(false)}
        >
          <Button
            data-testid="close-error-console"
            onClick={() => setCaptureConsole(false)}
          >
            Close Error Console
          </Button>
          <ErrorConsole />
        </Dialog>
      )}
      {entryPoint === "error-console" ? (
        <>
          <ErrorConsole />
          {isCaptureMode && <CaptureReady settingsOnly />}
        </>
      ) : entryPoint === "settings" ? (
        <MemoryRouter initialEntries={["/general"]}>
          <Settings />
          {isCaptureMode && <CaptureReady settingsOnly />}
        </MemoryRouter>
      ) : (
        <BrowserRouter>
          <IndexRebuildNotice>
            <ModelDownloadControl state={embeddingStartupState} />
          </IndexRebuildNotice>
          {/* Stays mounted so a later loss of write ownership does not reopen
              the startup choice. The badge slot exists only while read-only. */}
          <LibraryUpgradeControl badgeContainer={libraryBadgeContainer} />
          {startupReady && (
            <NavigationProvider>
              <HistoryNavigationProvider>
                <CollectionFilterProvider>
                  <ExpandedListProvider>
                    <FavoritesProvider>
                      <HistoryCountsProvider
                        enabled={embeddingStartupState === "available"}
                      >
                        <SmartFoldersProvider>
                          <TopicsProvider>
                            <FeedsProvider>
                              <SitesProvider
                                enabled={embeddingStartupState === "available"}
                              >
                                <TagsProvider
                                  enabled={
                                    embeddingStartupState === "available"
                                  }
                                >
                                  <TagCountsProvider
                                    enabled={
                                      embeddingStartupState === "available"
                                    }
                                  >
                                    <LibraryMatchesProvider>
                                      <Routes>
                                        <Route
                                          path="/"
                                          element={
                                            <AllEntitiesCountsProvider>
                                              <AppLayout
                                                libraryBadgeRef={
                                                  setLibraryBadgeContainer
                                                }
                                              />
                                              {isCaptureMode && (
                                                <CaptureReady />
                                              )}
                                            </AllEntitiesCountsProvider>
                                          }
                                        />
                                        <Route
                                          path="*"
                                          element={<Navigate to="/" replace />}
                                        />
                                      </Routes>
                                    </LibraryMatchesProvider>
                                  </TagCountsProvider>
                                </TagsProvider>
                              </SitesProvider>
                            </FeedsProvider>
                          </TopicsProvider>
                        </SmartFoldersProvider>
                      </HistoryCountsProvider>
                    </FavoritesProvider>
                  </ExpandedListProvider>
                </CollectionFilterProvider>
              </HistoryNavigationProvider>
            </NavigationProvider>
          )}
        </BrowserRouter>
      )}
    </>
  );
}
