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
 * Button sizes, from macOS 27 push buttons measured with `NSButton.sizeToFit()`
 * at control sizes small, regular, and large: heights of 20, 24, and 28 pt,
 * 13 pt text from regular up, and padding of about 10.5, 12, and 14 pt on
 * each side. MUI's small, medium, and large buttons take those three sizes.
 * Every button in Xaga takes its size from here.
 */
const buttonSize = {
  small: { minHeight: "1.25rem", padding: "0 0.625rem", fontSize: "0.6875rem" },
  medium: { minHeight: "1.5rem", padding: "0 0.75rem", fontSize: "0.8125rem" },
  large: { minHeight: "1.75rem", padding: "0 0.875rem", fontSize: "0.8125rem" },
};

/** A Button's border takes 0.0625rem of each side's padding. */
const buttonPadding = {
  small: { ...buttonSize.small, padding: "0 0.5625rem" },
  medium: { ...buttonSize.medium, padding: "0 0.6875rem" },
  large: { ...buttonSize.large, padding: "0 0.8125rem" },
};

/**
 * Icon button sizes. Small and medium are macOS icon-only push buttons at the
 * regular and large control sizes: 38 x 24 pt and 42 x 28 pt. Large is the
 * 2rem round toolbar button.
 */
const iconButtonSize = {
  small: {
    height: "1.5rem",
    width: "2.375rem",
    padding: 0,
    borderRadius: "var(--radius-capsule)",
  },
  medium: {
    height: "1.75rem",
    width: "2.625rem",
    padding: 0,
    borderRadius: "var(--radius-capsule)",
  },
  large: { height: "2rem", width: "2rem", padding: 0 },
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
      button: { textTransform: "none", fontWeight: 400 },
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
      MuiButtonBase: {
        // macOS buttons have no ripple.
        defaultProps: { disableRipple: true },
      },
      MuiButton: {
        styleOverrides: {
          // A macOS push button: a raised bezel with no hover change, a darker
          // fill while pressed, an accent focus ring from the keyboard, and the
          // accent fill for the default (contained) button.
          root: ({ ownerState, theme }) => {
            const filled = ownerState.variant === "contained";
            const plain =
              ownerState.color === "primary" || ownerState.color === "inherit";
            return {
              borderRadius: "var(--radius-capsule)",
              lineHeight: 1.25,
              // The border takes the place of the padding it adds, so the
              // button keeps the macOS width.
              border: "0.0625rem solid transparent",
              transition: "none",
              "&:active": { filter: "brightness(0.9)" },
              "&.Mui-focusVisible": {
                // The system's keyboard focus ring color: a translucent accent.
                outline: "0.1875rem solid -webkit-focus-ring-color",
                outlineOffset: 0,
              },
              "&.Mui-disabled": { opacity: 0.5 },
              ...(filled
                ? {
                    boxShadow: "none",
                    "&:hover": { boxShadow: "none" },
                    ...(plain && {
                      backgroundColor: "var(--control-accent)",
                      color: "#fff",
                      "&:hover": {
                        backgroundColor: "var(--control-accent)",
                        boxShadow: "none",
                      },
                    }),
                  }
                : {
                    backgroundColor: "var(--surface-raised)",
                    borderColor: "var(--control-border)",
                    boxShadow: "var(--control-shadow)",
                    color: plain ? theme.palette.text.primary : undefined,
                    "&:hover": { backgroundColor: "var(--surface-raised)" },
                  }),
            };
          },
          sizeSmall: buttonPadding.small,
          sizeMedium: buttonPadding.medium,
          sizeLarge: buttonPadding.large,
        },
      },
      MuiToggleButton: {
        styleOverrides: {
          root: { borderRadius: "var(--radius-capsule)", lineHeight: 1.25 },
          sizeSmall: buttonSize.small,
          sizeMedium: buttonSize.medium,
          sizeLarge: buttonSize.large,
        },
      },
      MuiIconButton: {
        styleOverrides: {
          sizeSmall: iconButtonSize.small,
          sizeMedium: iconButtonSize.medium,
          sizeLarge: iconButtonSize.large,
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
