import type { AnimationEventHandler, ReactNode } from "react";
import cx from "../../utils/cx";
import css from "./Icon.module.css";

export interface IconProps {
  className?: string;
  /** The size in a toolbar or a menu: `1.25rem` instead of `1.5rem`. */
  small?: boolean;
  "data-testid"?: string;
  onAnimationIteration?: AnimationEventHandler;
}

/** The frame of every icon Xaga draws. It is as large as its font size and takes
 *  the color of the text around it. It is hidden from assistive technology, so
 *  the control it is in needs a name. Other props are ignored, because MUI
 *  passes its own to the icons it is given. */
export function Icon({
  className,
  small,
  viewBox,
  children,
  "data-testid": testId,
  onAnimationIteration,
}: IconProps & { viewBox: string; children: ReactNode }) {
  return (
    <svg
      className={cx(css.Icon, small && css.Small, className)}
      viewBox={viewBox}
      data-testid={testId}
      onAnimationIteration={onAnimationIteration}
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}
