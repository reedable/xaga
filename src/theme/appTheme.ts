import { createTheme, type Theme } from "@mui/material";
import type { ThemeMode } from "../providers/AppearanceContext";

/** The macOS system accent for each appearance. Text on it stays legible. */
const accent: Record<ThemeMode, string> = {
  light: "#0a64d6",
  dark: "#0a84ff",
};

const surface: Record<ThemeMode, { content: string; raised: string }> = {
  light: { content: "#ffffff", raised: "#ffffff" },
  dark: { content: "#1e1e20", raised: "#2c2c2e" },
};

/**
 * The MUI theme for the interface chrome. Surface, fill, and separator colors
 * come from the CSS custom properties in index.css, so components and CSS
 * modules share one palette.
 */
export function createAppTheme(mode: ThemeMode): Theme {
  return createTheme({
    palette: {
      mode,
      primary: { main: accent[mode] },
      background: {
        default: surface[mode].content,
        paper: surface[mode].raised,
      },
      divider: mode === "dark" ? "rgba(255,255,255,0.1)" : "rgba(0,0,0,0.1)",
    },
    shape: { borderRadius: 8 },
    typography: {
      fontFamily:
        'system-ui, -apple-system, "SF Pro Text", "Helvetica Neue", sans-serif',
      button: { textTransform: "none", fontWeight: 500 },
    },
    components: {
      MuiPaper: {
        styleOverrides: {
          // Dark elevation overlays tint the surface; macOS uses flat fills.
          root: { backgroundImage: "none" },
        },
      },
      MuiPopover: {
        styleOverrides: {
          paper: {
            borderRadius: "var(--radius-popover)",
            boxShadow: "var(--popover-shadow)",
          },
        },
      },
      MuiMenu: {
        styleOverrides: {
          paper: {
            borderRadius: "var(--radius-popover)",
            boxShadow: "var(--popover-shadow)",
          },
          list: { padding: "0.25rem" },
        },
      },
      MuiAutocomplete: {
        styleOverrides: {
          paper: {
            borderRadius: "var(--radius-popover)",
            boxShadow: "var(--popover-shadow)",
          },
        },
      },
      MuiMenuItem: {
        styleOverrides: {
          root: { borderRadius: "0.375rem" },
        },
      },
      MuiDialog: {
        styleOverrides: {
          paper: {
            borderRadius: "1rem",
            boxShadow: "var(--popover-shadow)",
          },
        },
      },
      MuiButton: {
        styleOverrides: {
          root: { borderRadius: "var(--radius-capsule)" },
        },
      },
      MuiTabs: {
        styleOverrides: {
          // A segmented control: a recessed track with a raised active segment.
          root: {
            backgroundColor: "var(--fill-control-track)",
            borderRadius: "var(--radius-capsule)",
            padding: "0.125rem",
          },
          indicator: {
            backgroundColor: "var(--fill-control-active)",
            borderRadius: "var(--radius-capsule)",
            boxShadow: "var(--control-shadow)",
            height: "100%",
            zIndex: 0,
            transition: "none",
            "@media (prefers-reduced-motion: no-preference)": {
              transition: "all 0.2s ease",
            },
          },
        },
      },
      MuiTab: {
        styleOverrides: {
          root: {
            borderRadius: "var(--radius-capsule)",
            fontWeight: 500,
            position: "relative",
            textTransform: "none",
            zIndex: 1,
            "&.Mui-selected": { color: "inherit" },
          },
        },
      },
      MuiChip: {
        styleOverrides: {
          root: {
            borderColor: "var(--control-border)",
            fontSize: "0.8125rem",
          },
        },
      },
      MuiOutlinedInput: {
        styleOverrides: {
          notchedOutline: { borderColor: "var(--control-border)" },
        },
      },
    },
  });
}
