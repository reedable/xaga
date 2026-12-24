import { useState } from "react";
import cx from "../../utils/cx";
import type { IconProps } from "./Icon";
import { Outline } from "./Outline";
import css from "./RefreshIcon.module.css";

/** The reload arrow of Safari's address bar. From the top of the circle, the
 *  line runs straight to the arrowhead. The symbol is centered with its
 *  arrowhead, so the circle is lower than the middle.
 *
 *  While `spinning`, the circle moves to the middle and turns there. At the end,
 *  the icon completes its turn before it moves back. */
export function RefreshIcon({
  className,
  spinning = false,
  ...props
}: IconProps & { spinning?: boolean }) {
  const [turning, setTurning] = useState(spinning);
  if (spinning && !turning) setTurning(true);

  return (
    <Outline
      {...props}
      className={cx(css.Refresh, turning && css.Turning, className)}
      onAnimationIteration={() => {
        if (!spinning) setTurning(false);
      }}
    >
      <path d="M18.5 13.56A6.5 6.5 0 1 1 12 7.06h3.2" />
      <path d="m12.1 3.96 3.1 3.1-3.1 3.1" />
    </Outline>
  );
}
