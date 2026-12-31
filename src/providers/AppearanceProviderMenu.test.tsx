import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { PlatformContext, type Platform } from "../platform/Platform";
import SettingsContext, { type SettingsContextType } from "./SettingsContext";
import ErrorSinkContext from "./ErrorSinkContext";
import { AppearanceProvider } from "./AppearanceProvider";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
it("lets the console follow saved appearance changes without subscribing to menu writes", async () => {
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener() {},
    removeEventListener() {},
  }));
  let themeChanged = (_theme: string) => {};
  let xagaColorsChanged = (_value: boolean) => {};
  const subscribe = vi.fn(async () => () => {});
  const save = vi.fn();
  const platform = {
    getTheme: async () => "light",
    getSystemAccent: async () => null,
    getShowSidebar: async () => true,
    getShowInspector: async () => true,
    getXagaColors: async () => true,
    getHtmlReaderView: async () => "summary",
    getHtmlReaderPrefs: async () => ({
      fontFamily: "system",
      fontSize: 16,
      lineHeight: 1.5,
    }),
    onSetTheme: subscribe,
    onHtmlReaderView: subscribe,
    onShowSidebar: subscribe,
    onThemeChangedFromSettings: async (callback: (value: string) => void) => {
      themeChanged = callback;
      return () => {};
    },
    onXagaColorsChanged: async (callback: (value: boolean) => void) => {
      xagaColorsChanged = callback;
      return () => {};
    },
    onHtmlReaderViewChangedFromSettings: async () => () => {},
    onHtmlReaderFontFamilyChanged: async () => () => {},
    onHtmlReaderFontSizeChanged: async () => () => {},
    onHtmlReaderLineHeightChanged: async () => () => {},
  } as unknown as Platform;
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  try {
    await act(async () =>
      root.render(
        <PlatformContext.Provider value={platform}>
          <ErrorSinkContext.Provider value={{ pushError: vi.fn() }}>
            <SettingsContext.Provider
              value={
                {
                  saveSettings: save,
                  refreshVersion: 0,
                } as unknown as SettingsContextType
              }
            >
              <AppearanceProvider handleMenuActions={false}>
                <div />
              </AppearanceProvider>
            </SettingsContext.Provider>
          </ErrorSinkContext.Provider>
        </PlatformContext.Provider>
      )
    );
    expect(document.documentElement.dataset.theme).toBe("light");
    await act(async () => themeChanged("dark"));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.dataset.palette).toBe("macos xaga");
    await act(async () => xagaColorsChanged(false));
    expect(document.documentElement.dataset.palette).toBe("macos");
    expect(subscribe).not.toHaveBeenCalled();
    expect(save).not.toHaveBeenCalled();
  } finally {
    await act(async () => root.unmount());
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
  }
});
