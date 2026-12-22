import {
  SvgIcon,
  type IconButtonProps,
  type SvgIconProps,
} from "@mui/material";
import { IconButton } from "./controls/IconButton";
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
      size="large"
      {...props}
      title={title}
      className={cx(css.Circle, className)}
    />
  );
}

/** The thin chevron on Back and Forward, as in Safari and Finder. */
function Chevron({ d, ...props }: SvgIconProps & { d: string }) {
  return (
    <SvgIcon {...props} viewBox="0 0 24 24">
      <path
        d={d}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </SvgIcon>
  );
}

export function BackChevron(props: SvgIconProps) {
  return <Chevron {...props} d="M14.5 5.5 8 12l6.5 6.5" />;
}

export function ForwardChevron(props: SvgIconProps) {
  return <Chevron {...props} d="M9.5 5.5 16 12l-6.5 6.5" />;
}

/** The hairline between the buttons of a ToolbarCapsule, as between Safari's
 *  Back and Forward. */
export function ToolbarDivider() {
  return <span aria-hidden="true" className={css.Divider} />;
}
