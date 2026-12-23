import { createTheme, type Theme, type ThemeOptions } from "@mui/material";
import type { ThemeMode } from "../providers/AppearanceContext";
import { createElement } from "react";
import {
  CheckboxMixedIcon,
  CheckboxOffIcon,
  CheckboxOnIcon,
} from "../components/controls/CheckboxIcons";
import { buttonVariantStyles } from "./buttonVariants";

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
 * Icon button sizes: squares at the small, medium, and large control heights.
 * Large is the 2rem toolbar button.
 */
const iconButtonSize = {
  small: { height: "1.5rem", width: "1.5rem", padding: 0 },
  medium: { height: "1.75rem", width: "1.75rem", padding: 0 },
  large: { height: "2rem", width: "2rem", padding: 0 },
};

/**
 * The MUI theme for the interface chrome. Surface, fill, and separator colors
 * come from the CSS custom properties in palette/ and index.css, so components
 * and CSS modules share one palette.
 */
export function createAppTheme(mode: ThemeMode): Theme {
  // MUI reads `colorSpace` at runtime but does not declare it on ThemeOptions.
  const options: ThemeOptions & { colorSpace: string } = {
    // The accent is a CSS variable, so the theme derives its tints and contrast
    // text with CSS color functions instead of parsing a color value.
    colorSpace: "oklch",
    palette: {
      mode,
      // MUI would derive black or white text from the accent. macOS has one color.
      primary: { main: "var(--accent)", contrastText: "var(--on-accent)" },
      error: { main: "var(--destructive)" },
      background: {
        default: "var(--surface-content)",
        paper: "var(--surface-raised)",
      },
      divider: "var(--separator)",
      text: {
        primary: "var(--text-primary)",
        secondary: "var(--text-secondary)",
      },
    },
    shape: { borderRadius: 8 },
    typography: {
      fontFamily:
        'system-ui, -apple-system, "SF Pro Text", "Helvetica Neue", sans-serif',
      button: { textTransform: "none", fontWeight: 400 },
    },
    components: {
      MuiCssBaseline: {
        styleOverrides: {
          // MUI's `antialiased` draws text about 25% thinner than macOS does.
          html: { WebkitFontSmoothing: "auto" },
        },
      },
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
          // The item under the pointer or the keyboard focus is filled, as in a
          // macOS menu. Only one is: with the focus on one item, another under
          // the pointer is gray, so the focus never disappears.
          root: {
            borderRadius: "0.375rem",
            "&&:hover, &&.Mui-focusVisible": {
              backgroundColor: "var(--control-accent)",
              color: "var(--on-accent)",
              "& .MuiListItemIcon-root.MuiListItemIcon-root.MuiListItemIcon-root, & .MuiSvgIcon-root.MuiSvgIcon-root.MuiSvgIcon-root":
                { color: "inherit" },
            },
            ".MuiList-root:has(> .Mui-focusVisible) > &&:hover:not(.Mui-focusVisible)":
              {
                backgroundColor: "var(--fill-hover)",
                color: "inherit",
              },
          },
        },
      },
      MuiDialog: {
        styleOverrides: {
          // macOS sheets match the window; alerts are lighter.
          root: {
            "&[data-sheet='prompt'] .MuiDialog-paper": {
              width: "var(--width-prompt)",
            },
            "&[data-sheet='editor'] .MuiDialog-paper": {
              width: "var(--width-editor)",
            },
            "&[data-sheet='report'] .MuiDialog-paper": {
              width: "var(--width-report)",
            },
            "&[data-alert] .MuiDialog-paper": {
              backgroundColor: "var(--system-alert-background)",
              borderRadius: "1.625rem",
              width: "var(--width-alert)",
            },
            "&[data-alert='detailed'] .MuiDialog-paper": {
              width: "var(--width-alert-detailed)",
            },
          },
          paper: {
            backgroundColor: "var(--system-window-background)",
            borderRadius: "1rem",
            boxShadow: "var(--popover-shadow)",
          },
        },
      },
      // Measured in Mail. A sheet has a large centered title, a rule above its
      // buttons, and 20 pt on every side. An alert is all in 13 pt text, and its
      // buttons are capsules that fill its width, the last one on top.
      MuiDialogTitle: {
        styleOverrides: {
          root: {
            fontSize: "1.375rem",
            fontWeight: 700,
            lineHeight: 1.25,
            overflowWrap: "anywhere",
            padding:
              "var(--space-inset) var(--space-inset) calc(var(--space-title) - 0.25rem)",
            textAlign: "center",
            "[data-alert] &": {
              fontSize: "0.8125rem",
              padding:
                "var(--space-inset) var(--space-alert-inset) var(--space-row)",
              textAlign: "start",
            },
          },
        },
      },
      MuiDialogContent: {
        styleOverrides: {
          root: {
            fontSize: "0.8125rem",
            lineHeight: 1.25,
            padding: "0 var(--space-inset) var(--space-inset)",
            // Room for the focus ring of a first field, which scrolling clips.
            ".MuiDialogTitle-root + &": { paddingTop: "0.25rem" },
            "[data-alert] &, [data-alert] .MuiDialogTitle-root + &": {
              padding: "0 var(--space-alert-inset) var(--space-alert-actions)",
            },
            "& .MuiAlert-root, & .MuiAlertTitle-root": { fontSize: "inherit" },
          },
        },
      },
      // Drawn as a macOS notification: a neutral panel where only the icon has the
      // color of the severity.
      MuiSnackbar: {
        styleOverrides: {
          root: {
            "& .MuiAlert-root": {
              backgroundColor: "var(--system-alert-background)",
              borderRadius: "1rem",
              boxShadow: "var(--popover-shadow)",
              color: "var(--text-primary)",
              fontSize: "0.8125rem",
              lineHeight: 1.25,
              padding: "var(--space-row) var(--space-title)",
              width:
                "min(var(--width-notification), 100vw - 2 * var(--space-inset))",
            },
            "& .MuiAlert-message": { flex: 1, overflowWrap: "anywhere" },
            "& .MuiAlert-colorError .MuiAlert-icon": {
              color: "var(--destructive)",
            },
            "& .MuiAlert-colorWarning .MuiAlert-icon": {
              color: "var(--warning)",
            },
            "& .MuiAlert-colorInfo .MuiAlert-icon": { color: "var(--accent)" },
          },
        },
      },
      MuiDialogContentText: {
        styleOverrides: {
          root: {
            color: "var(--text-primary)",
            fontSize: "inherit",
            lineHeight: "inherit",
          },
        },
      },
      MuiDialogActions: {
        defaultProps: { disableSpacing: true },
        styleOverrides: {
          root: {
            borderTop: "var(--border)",
            gap: "var(--space-related)",
            padding: "var(--space-inset)",
            "[data-alert] &": {
              borderTop: 0,
              flexWrap: "wrap-reverse",
              gap: "var(--space-alert-action)",
              padding:
                "0 var(--space-alert-actions) var(--space-alert-actions)",
            },
            // Two buttons share a line when both fit. Three never do.
            "[data-alert] & > .MuiButton-root": {
              borderRadius: "var(--radius-capsule)",
              flex: "1 1 calc(50% - var(--space-alert-action) / 2)",
              minHeight: "1.75rem",
              minWidth: "max-content",
            },
            "[data-alert] &:has(> :nth-of-type(3)) > .MuiButton-root": {
              flexBasis: "100%",
            },
          },
        },
      },
      MuiButtonBase: {
        // macOS buttons have no ripple.
        defaultProps: { disableRipple: true },
      },
      MuiButton: {
        styleOverrides: {
          // As in macOS 27, small and regular buttons are rounded rectangles
          // and large ones are capsules.
          root: {
            borderRadius: "var(--radius-control)",
            lineHeight: 1.25,
            // The border takes the place of the padding it adds, so the button
            // keeps the macOS width.
            border: "0.0625rem solid transparent",
            boxShadow: "none",
            ...buttonVariantStyles,
          },
          sizeSmall: buttonPadding.small,
          sizeMedium: buttonPadding.medium,
          sizeLarge: {
            ...buttonPadding.large,
            borderRadius: "var(--radius-capsule)",
          },
        },
      },
      MuiToggleButton: {
        styleOverrides: {
          root: { borderRadius: "var(--radius-control)", lineHeight: 1.25 },
          sizeSmall: buttonSize.small,
          sizeMedium: buttonSize.medium,
          sizeLarge: buttonSize.large,
        },
      },
      MuiToggleButtonGroup: {
        styleOverrides: {
          root: {
            "& .MuiToggleButton-root.Mui-selected, & .MuiToggleButton-root.Mui-selected:hover":
              {
                backgroundColor: "var(--control-accent)",
                color: "var(--on-accent)",
              },
          },
        },
      },
      MuiIconButton: {
        styleOverrides: {
          root: buttonVariantStyles,
          sizeSmall: iconButtonSize.small,
          sizeMedium: iconButtonSize.medium,
          sizeLarge: iconButtonSize.large,
        },
      },
      MuiTabs: {
        styleOverrides: {
          // A segmented control: a track with a filled active segment.
          root: {
            backgroundColor: "var(--system-control)",
            borderRadius: "var(--radius-control)",
          },
          indicator: {
            backgroundColor: "var(--control-accent)",
            borderRadius: "var(--radius-control)",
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
            borderRadius: "var(--radius-control)",
            fontWeight: 500,
            position: "relative",
            textTransform: "none",
            zIndex: 1,
            "&.Mui-selected": { color: "var(--on-accent)" },
          },
        },
      },
      MuiChip: {
        styleOverrides: {
          root: {
            borderColor: "var(--control-border)",
            fontSize: "0.8125rem",
            "&.MuiChip-filled.MuiChip-colorPrimary": {
              backgroundColor: "var(--control-accent)",
            },
          },
        },
      },
      MuiCheckbox: {
        // Mail's 16 pt checkbox.
        defaultProps: {
          icon: createElement(CheckboxOffIcon),
          checkedIcon: createElement(CheckboxOnIcon),
          indeterminateIcon: createElement(CheckboxMixedIcon),
        },
        styleOverrides: {
          root: {
            padding: "0.25rem",
            "&:hover": { backgroundColor: "transparent" },
            "&.Mui-disabled": { opacity: 0.5 },
            "&.Mui-focusVisible .MuiSvgIcon-root": {
              borderRadius: "0.25rem",
              outline: "0.1875rem solid var(--focus-ring)",
            },
          },
        },
      },
      MuiSwitch: {
        defaultProps: { disableRipple: true },
        styleOverrides: {
          // 36 by 16 pt with a wide thumb, as in System Settings on macOS 27.
          root: {
            borderRadius: "var(--radius-capsule)",
            flexShrink: 0,
            height: "1rem",
            overflow: "visible",
            padding: 0,
            width: "2.25rem",
            "&:has(.Mui-focusVisible)": {
              outline: "0.1875rem solid var(--focus-ring)",
            },
          },
          thumb: {
            borderRadius: "var(--radius-capsule)",
            boxShadow: "none",
            color: "var(--on-accent)",
            height: "0.8125rem",
            width: "1.3125rem",
          },
          track: {
            backgroundColor: "var(--system-control-off)",
            borderRadius: "var(--radius-capsule)",
            opacity: 1,
          },
          switchBase: {
            padding: "0.09375rem",
            "&:hover": { backgroundColor: "transparent" },
            "&.Mui-checked": {
              transform: "translateX(0.75rem)",
              "&:hover": { backgroundColor: "transparent" },
            },
            "&.Mui-checked + .MuiSwitch-track": {
              backgroundColor: "var(--control-accent)",
              opacity: 1,
            },
            "&.Mui-disabled + .MuiSwitch-track": { opacity: 0.5 },
          },
        },
      },
      MuiFormControlLabel: {
        styleOverrides: {
          // The switch has no padding of its own to hold its label away.
          root: {
            "&:has(> .MuiSwitch-root)": {
              gap: "0.5rem",
              marginInlineStart: 0,
              paddingBlock: "0.375rem",
            },
          },
        },
      },
      MuiInputBase: {
        styleOverrides: {
          input: {
            "&::placeholder": { color: "var(--text-secondary)", opacity: 1 },
          },
        },
      },
      // Text fields follow Mail on macOS 27: the label stands above the field,
      // and focus draws a ring around it. The large size is 35 pt tall.
      MuiInputLabel: {
        defaultProps: { shrink: true },
        styleOverrides: {
          outlined: {
            color: "var(--text-primary)",
            fontSize: "0.8125rem",
            fontWeight: 400,
            lineHeight: 1.25,
            marginBottom: "0.375rem",
            maxWidth: "100%",
            position: "static",
            transform: "none",
            "&.Mui-focused": { color: "var(--text-primary)" },
          },
        },
      },
      MuiOutlinedInput: {
        styleOverrides: {
          root: ({ ownerState }) => ({
            backgroundColor: "var(--system-field)",
            borderRadius: "var(--radius-field)",
            ...(ownerState.size !== "small" && {
              fontSize: "0.9375rem",
              ...(ownerState.multiline && { padding: "0.5rem" }),
            }),
            "&.Mui-focused": {
              outline: "0.1875rem solid var(--focus-ring)",
              outlineOffset: 0,
            },
            // macOS fields do not change under the pointer.
            "&:hover:not(.Mui-error) .MuiOutlinedInput-notchedOutline": {
              borderColor: "var(--control-border)",
            },
            "&.Mui-focused:not(.Mui-error) .MuiOutlinedInput-notchedOutline": {
              borderColor: "transparent",
            },
            "&.Mui-focused .MuiOutlinedInput-notchedOutline": {
              borderWidth: "0.0625rem",
            },
          }),
          input: ({ ownerState }) =>
            ownerState.multiline || ownerState.size === "small"
              ? {}
              : {
                  height: "1.1875rem",
                  paddingBlock: "0.5rem",
                  ...(!ownerState.startAdornment && {
                    paddingInlineStart: "0.5rem",
                  }),
                },
          // The label no longer interrupts the outline.
          notchedOutline: {
            borderColor: "var(--control-border)",
            top: 0,
            "& legend": { display: "none" },
          },
        },
      },
    },
  };
  return createTheme(options);
}
