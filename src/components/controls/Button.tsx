import {
  Button as MuiButton,
  IconButton as MuiIconButton,
  type ButtonProps as MuiButtonProps,
  type IconButtonProps,
} from "@mui/material";
import type { ButtonVariant } from "../../theme/buttonVariants";

export interface ButtonProps extends Omit<MuiButtonProps, "variant" | "color"> {
  /** What the button means. Defaults to `normal`, or `plain` for an icon. */
  variant?: ButtonVariant;
  /** Rounds the ends of a small or regular button, for one that is inside a
   *  capsule or beside chips. A large button always has round ends. */
  capsule?: boolean;
  /** Shows only an icon, in a round button. Name it with `aria-label`. */
  iconOnly?: boolean;
  /** Offsets an icon at the edge of a field. Icon-only buttons only. */
  edge?: IconButtonProps["edge"];
  /** Fills the button with the accent while its panel or option is on. */
  selected?: boolean;
}

/** The one Button. A caller picks a variant and a size; the look comes from
 *  `src/theme/`. Do not import MUI's Button directly. */
export function Button({
  iconOnly = false,
  variant = iconOnly ? "plain" : "normal",
  selected = false,
  capsule = false,
  edge,
  ...props
}: ButtonProps) {
  const state = {
    "data-variant": variant,
    "data-selected": selected || undefined,
  };
  if (iconOnly) return <MuiIconButton {...props} {...state} edge={edge} />;
  return (
    <MuiButton {...props} {...state} data-capsule={capsule || undefined} />
  );
}
