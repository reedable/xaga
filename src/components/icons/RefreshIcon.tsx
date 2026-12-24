import cx from "../../utils/cx";
import type { IconProps } from "./Icon";
import css from "./Icon.module.css";
import { Outline } from "./Outline";

/** The reload arrow of Safari's address bar. From the top of the circle, the
 *  line runs straight to the arrowhead. The symbol is centered with its
 *  arrowhead, so the circle is lower than the middle, and the icon turns around
 *  the circle. */
export function RefreshIcon({ className, ...props }: IconProps) {
  return (
    <Outline {...props} className={cx(css.Refresh, className)}>
      <path d="M18.5 13.56A6.5 6.5 0 1 1 12 7.06h3.2" />
      <path d="m12.1 3.96 3.1 3.1-3.1 3.1" />
    </Outline>
  );
}
