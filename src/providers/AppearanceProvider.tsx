import { CssBaseline, ThemeProvider } from "@mui/material";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { useSettings } from "../hooks/useSettings";
import { useErrorSink } from "../hooks/useErrorSink";
import { usePlatform } from "../platform/Platform";
import type { HtmlReaderView } from "../types";
import { createAppTheme } from "../theme/appTheme";
import { paletteAttribute } from "../palette/layers";
import type { FontFamily } from "../utils/FontFamily";
import AppearanceContext, {
  HTML_READER_FONT_SIZE_DEFAULT,
  HTML_READER_LINE_HEIGHT_DEFAULT,
  type ThemeMode,
  type ThemeSetting,
} from "./AppearanceContext";
import { initialThemeSetting } from "./initialThemeSetting";
import { initialXagaColors } from "./initialXagaColors";

function systemPrefersDark(): boolean {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function AppearanceProvider({
  children,
  handleMenuActions = true,
}: {
  children: ReactNode;
  handleMenuActions?: boolean;
}) {
  const platform = usePlatform();
  const { saveSettings, refreshVersion } = useSettings();
  const { pushError } = useErrorSink();
  const [systemDark, setSystemDark] = useState(systemPrefersDark);
  const [systemAccent, setSystemAccent] = useState<string | null>(null);
  const [themeSetting, setThemeSetting] =
    useState<ThemeSetting>(initialThemeSetting);
  const [xagaColors, setXagaColorsState] = useState(initialXagaColors);

  const [htmlReaderView, setHtmlReaderView] =
    useState<HtmlReaderView>("summary");
  const [htmlReaderViewReady, setHtmlReaderViewReady] = useState(false);

  const [htmlReaderFontFamily, setHtmlReaderFontFamilyState] =
    useState<FontFamily>("system");

  const [htmlReaderFontSize, setHtmlReaderFontSizeState] = useState(
    HTML_READER_FONT_SIZE_DEFAULT
  );

  const [htmlReaderLineHeight, setHtmlReaderLineHeightState] = useState(
    HTML_READER_LINE_HEIGHT_DEFAULT
  );

  const [showSidebar, setShowSidebarState] = useState(true);
  const [showInspector, setShowInspectorState] = useState<boolean>();

  const themeMode: ThemeMode =
    themeSetting === "auto" ? (systemDark ? "dark" : "light") : themeSetting;

  const muiTheme = useMemo(() => createAppTheme(themeMode), [themeMode]);

  const changeThemeSetting = useCallback(
    (t: ThemeSetting) => {
      void saveSettings(() => platform.setTheme(t)).then((saved) => {
        if (saved) setThemeSetting(t);
      });
    },
    [platform, saveSettings]
  );

  const changeHtmlReaderView = useCallback(
    (v: HtmlReaderView) => {
      void saveSettings(() => platform.setHtmlReaderView(v)).then((saved) => {
        if (saved) setHtmlReaderView(v);
      });
    },
    [platform, saveSettings]
  );

  const setHtmlReaderFontFamily = useCallback(
    (value: FontFamily) => {
      void saveSettings(() => platform.setHtmlReaderFontFamily(value)).then(
        (saved) => {
          if (saved) setHtmlReaderFontFamilyState(value);
        }
      );
    },
    [platform, saveSettings]
  );

  const setHtmlReaderFontSize = useCallback(
    (value: number) => {
      void saveSettings(() => platform.setHtmlReaderFontSize(value)).then(
        (saved) => {
          if (saved) setHtmlReaderFontSizeState(value);
        }
      );
    },
    [platform, saveSettings]
  );

  const setHtmlReaderLineHeight = useCallback(
    (value: number) => {
      void saveSettings(() => platform.setHtmlReaderLineHeight(value)).then(
        (saved) => {
          if (saved) setHtmlReaderLineHeightState(value);
        }
      );
    },
    [platform, saveSettings]
  );

  const setShowSidebar = useCallback(
    (value: boolean) => {
      void saveSettings(() => platform.setShowSidebar(value)).then((saved) => {
        if (saved) setShowSidebarState(value);
      });
    },
    [platform, saveSettings]
  );

  const setShowInspector = useCallback(
    (value: boolean) => {
      void saveSettings(() => platform.setShowInspector(value)).then(
        (saved) => {
          if (saved) setShowInspectorState(value);
        }
      );
    },
    [platform, saveSettings]
  );

  const setXagaColors = useCallback(
    (value: boolean) => {
      void saveSettings(() => platform.setXagaColors(value)).then((saved) => {
        if (saved) setXagaColorsState(value);
      });
    },
    [platform, saveSettings]
  );

  // Load the persisted palette setting on startup.
  useEffect(() => {
    platform.getXagaColors().then(setXagaColorsState).catch(pushError);
  }, [platform, pushError, refreshVersion]);

  // The stylesheet applies the palette layers that this attribute lists.
  useEffect(() => {
    document.documentElement.dataset.palette = paletteAttribute({
      xaga: xagaColors,
    });
  }, [xagaColors]);

  // Load persisted theme on startup.
  useEffect(() => {
    platform
      .getTheme()
      .then((t) => setThemeSetting(t as ThemeSetting))
      .catch(pushError);
  }, [platform, pushError, refreshVersion]);

  // The system accent replaces the app's own accent. Read it again when the
  // window regains focus, which is when the user returns from System Settings,
  // and when the appearance changes, because the accent differs between them.
  useEffect(() => {
    let active = true;
    const apply = () => {
      platform
        .getSystemAccent()
        .then((accent) => {
          if (active) setSystemAccent(accent);
        })
        .catch(pushError);
    };
    apply();
    window.addEventListener("focus", apply);
    return () => {
      active = false;
      window.removeEventListener("focus", apply);
    };
  }, [platform, pushError, themeMode]);

  useEffect(() => {
    if (!systemAccent) return;
    const { style } = document.documentElement;
    style.setProperty("--accent", systemAccent);
    return () => {
      style.removeProperty("--accent");
    };
  }, [systemAccent]);

  // Load persisted show_sidebar on startup.
  useEffect(() => {
    platform.getShowSidebar().then(setShowSidebarState).catch(pushError);
  }, [platform, pushError, refreshVersion]);

  // Load persisted show_inspector on startup.
  useEffect(() => {
    platform
      .getShowInspector()
      .then(setShowInspectorState)
      .catch((error: unknown) => {
        pushError(error);
        setShowInspectorState((current) => current ?? true);
      });
  }, [platform, pushError, refreshVersion]);

  // Load persisted html reader view on startup.
  useEffect(() => {
    platform
      .getHtmlReaderView()
      .then((v) => setHtmlReaderView(v as HtmlReaderView))
      .catch(pushError)
      .finally(() => setHtmlReaderViewReady(true));
  }, [platform, pushError, refreshVersion]);

  // Load persisted html reader prefs on startup.
  useEffect(() => {
    platform
      .getHtmlReaderPrefs()
      .then(({ fontFamily, fontSize, lineHeight }) => {
        setHtmlReaderFontFamilyState(fontFamily as FontFamily);
        setHtmlReaderFontSizeState(fontSize);
        setHtmlReaderLineHeightState(lineHeight);
      })
      .catch(pushError);
  }, [platform, pushError, refreshVersion]);

  // Keep data-theme attribute in sync for CSS consumers.
  useEffect(() => {
    document.documentElement.setAttribute("data-theme", themeMode);
    document.documentElement.style.colorScheme = themeMode;
    document.documentElement.style.backgroundColor =
      "var(--system-window-background)";
  }, [themeMode]);

  // Track system color-scheme changes so Auto mode reacts in real time.
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);

  // The console follows saved appearance but does not duplicate menu writes.
  useEffect(() => {
    if (!handleMenuActions) return;
    const unlistens = [
      platform.onSetTheme((t) => changeThemeSetting(t as ThemeSetting)),
      platform.onHtmlReaderView((v) => changeHtmlReaderView(v)),
      platform.onShowSidebar((show) => setShowSidebar(show)),
    ];

    return () => {
      unlistens.forEach((p) => p.then((fn) => fn()));
    };
  }, [
    platform,
    changeThemeSetting,
    changeHtmlReaderView,
    setShowSidebar,
    handleMenuActions,
  ]);

  // Settings window sync — update state directly (Rust already persisted the value).
  useEffect(() => {
    const unlistens = [
      platform.onThemeChangedFromSettings((t) =>
        setThemeSetting(t as ThemeSetting)
      ),
      platform.onXagaColorsChanged(setXagaColorsState),
      platform.onHtmlReaderViewChangedFromSettings((v) => setHtmlReaderView(v)),
      platform.onHtmlReaderFontFamilyChanged((v) =>
        setHtmlReaderFontFamilyState(v as FontFamily)
      ),
      platform.onHtmlReaderFontSizeChanged(setHtmlReaderFontSizeState),
      platform.onHtmlReaderLineHeightChanged(setHtmlReaderLineHeightState),
    ];

    return () => {
      unlistens.forEach((p) => p.then((fn) => fn()));
    };
  }, [platform]);

  const value = useMemo(
    () => ({
      htmlReaderView,
      htmlReaderViewReady,
      setHtmlReaderView,
      changeHtmlReaderView,
      themeSetting,
      changeThemeSetting,
      themeMode,
      systemAccent,
      xagaColors,
      setXagaColors,
      htmlReaderFontFamily,
      setHtmlReaderFontFamily,
      htmlReaderFontSize,
      setHtmlReaderFontSize,
      htmlReaderLineHeight,
      setHtmlReaderLineHeight,
      showSidebar,
      setShowSidebar,
      showInspector,
      setShowInspector,
    }),
    [
      htmlReaderView,
      htmlReaderViewReady,
      changeHtmlReaderView,
      themeSetting,
      changeThemeSetting,
      themeMode,
      systemAccent,
      xagaColors,
      setXagaColors,
      htmlReaderFontFamily,
      setHtmlReaderFontFamily,
      htmlReaderFontSize,
      setHtmlReaderFontSize,
      htmlReaderLineHeight,
      setHtmlReaderLineHeight,
      showSidebar,
      setShowSidebar,
      showInspector,
      setShowInspector,
    ]
  );

  return (
    <AppearanceContext.Provider value={value}>
      <ThemeProvider theme={muiTheme}>
        <CssBaseline />
        {children}
      </ThemeProvider>
    </AppearanceContext.Provider>
  );
}
