import { IconButton, type IconButtonProps } from "@mui/material";
import type { ComponentProps } from "react";
import cx from "../utils/cx";
import css from "./ToolbarControls.module.css";

/** A capsule that groups toolbar buttons, or holds the address bar. */
export function ToolbarCapsule({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cx(css.Capsule, className)} />;
}

/** A standalone round toolbar button. Toggle buttons that sit inside a
 *  ToolbarCapsule are plain IconButtons and style their own pressed state. */
export function ToolbarCircleButton({
  className,
  title,
  ...props
}: IconButtonProps) {
  return (
    <IconButton
      size="small"
      {...props}
      title={title}
      className={cx(css.Circle, className)}
    />
  );
}
