import { useMediaQuery } from "@mui/material";
import { useState, type CSSProperties } from "react";
import cx from "../../utils/cx";
import { RefreshIcon } from "../icons/RefreshIcon";
import { IconButton, type IconButtonProps } from "./IconButton";
import css from "./RefreshButton.module.css";

/** An `IconButton` that refreshes something. Its icon turns while `refreshing`,
 *  and completes its turn at the end. Say what it refreshes with `aria-label`,
 *  and set `disabled` if it cannot start a second refresh. */
export function RefreshButton({
  refreshing,
  refreshingColor,
  title,
  className,
  ...props
}: Omit<IconButtonProps, "children" | "title"> & {
  refreshing: boolean;
  /** The color of the icon while it turns, such as `var(--accent)`. By default,
   *  the icon keeps the color of the button. */
  refreshingColor?: string;
  title: string;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const [completing, setCompleting] = useState(refreshing);
  if (refreshing && !completing) setCompleting(true);
  // Without motion, there is no turn to complete.
  const turning = refreshing || (animate && completing);

  return (
    // The title is here because a disabled button shows no tooltip.
    <span
      className={cx(css.RefreshButton, className)}
      style={{ "--refreshing-color": refreshingColor } as CSSProperties}
      title={title}
      onAnimationIteration={() => {
        if (!refreshing) setCompleting(false);
      }}
    >
      <IconButton {...props}>
        <RefreshIcon small className={cx(css.Icon, turning && css.Turning)} />
      </IconButton>
    </span>
  );
}
