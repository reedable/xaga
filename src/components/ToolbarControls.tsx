import { IconButton, type IconButtonProps } from "./controls/IconButton";
import type { ComponentProps } from "react";
import cx from "../utils/cx";
import css from "./ToolbarControls.module.css";

/** A capsule that groups toolbar buttons, or holds the address bar. */
export function ToolbarCapsule({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cx(css.Capsule, className)} />;
}

/** A standalone round toolbar button. Buttons inside a ToolbarCapsule are plain
 *  IconButtons, because the capsule draws the fill. */
export function ToolbarCircleButton({ title, ...props }: IconButtonProps) {
  return <IconButton size="large" {...props} title={title} variant="toolbar" />;
}

/** The hairline between the buttons of a ToolbarCapsule, as between Safari's
 *  Back and Forward. */
export function ToolbarDivider() {
  return <span aria-hidden="true" className={css.Divider} />;
}
