import type { CSSObject } from "@mui/material/styles";

/**
 * What a button means, which decides how it looks. The names follow the button
 * roles and styles in Apple's Human Interface Guidelines. See
 * docs/conventions/interface/ui_styling.md for when to use each.
 */
export type ButtonVariant =
  | "normal"
  | "primary"
  | "destructive"
  | "toolbar"
  | "plain"
  | "link";

/** A fill that does not change on hover, as in macOS. */
function filled(backgroundColor: string, color: string): CSSObject {
  return {
    backgroundColor,
    color,
    "&:hover": { backgroundColor },
  };
}

const contrastOutline: CSSObject = {
  "@media (prefers-contrast: more)": { borderColor: "currentColor" },
};

const variants: Record<ButtonVariant, CSSObject> = {
  normal: {
    ...filled("var(--system-control)", "var(--text-primary)"),
    ...contrastOutline,
  },
  primary: filled("var(--control-accent)", "var(--on-accent)"),
  destructive: {
    ...filled("var(--system-control-destructive)", "var(--on-destructive)"),
    ...contrastOutline,
  },
  toolbar: {
    ...filled("var(--system-toolbar-control)", "var(--text-primary)"),
    border: "0.0625rem solid var(--control-border)",
    boxShadow: "var(--control-shadow)",
  },
  // No fill of its own, so a caller's state color, such as a bookmark's, shows.
  plain: {},
  link: {
    ...filled("transparent", "var(--link)"),
    minWidth: 0,
    paddingInline: 0,
    "&:hover": { backgroundColor: "transparent", textDecoration: "underline" },
  },
};

/** The rules shared by labeled and icon-only buttons in the MUI theme. */
export const buttonVariantStyles: CSSObject = {
  transition: "none",
  "&:active": { filter: "brightness(0.9)" },
  "&.Mui-focusVisible": {
    outline: "0.1875rem solid var(--focus-ring)",
    outlineOffset: 0,
  },
  ...Object.fromEntries(
    Object.entries(variants).map(([name, style]) => [
      `&[data-variant="${name}"]`,
      style,
    ])
  ),
  // A disabled button loses its color, so a disabled default button looks like
  // any other. A toolbar button keeps its fill and dims its icon.
  "&.Mui-disabled": { color: "var(--text-disabled)" },
  '&.Mui-disabled:is([data-variant="normal"], [data-variant="primary"], [data-variant="destructive"])':
    { backgroundColor: "var(--system-control-disabled)" },
  // As in Mail, an open panel or a chosen option fills with the accent. Inside
  // a toolbar capsule the fill sits within the capsule's outline, while the
  // button keeps its full hit area.
  "&[data-selected]": {
    ...filled("var(--control-accent)", "var(--on-accent)"),
    backgroundClip: "padding-box",
    border: "0.125rem solid transparent",
    svg: { color: "var(--on-accent)" },
  },
};
