import cx from "../../utils/cx";
import type { IconProps } from "./Icon";
import css from "./Icon.module.css";
import { Outline } from "./Outline";

/** The reload arrow of Safari's address bar. The arrowhead rides on the circle,
 *  a little past its top. The symbol is centered with its arrowhead, so the
 *  circle is lower than the middle, and the icon turns around the circle. */
export function RefreshIcon({ className, ...props }: IconProps) {
  return (
    <Outline {...props} className={cx(css.Refresh, className)}>
      <path d="M18.5 13.2A6.5 6.5 0 1 1 14.86 7.36" />
      <path d="m11.76 4.26 3.1 3.1-3.1 3.1" />
    </Outline>
  );
}
