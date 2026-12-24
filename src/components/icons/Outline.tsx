import type { CSSProperties, ReactNode } from "react";
import { Icon, type IconProps } from "./Icon";
import css from "./Icon.module.css";

/** The line of a toolbar icon beside regular text, on a 24-unit grid. */
export const LINE = 1.75;

/** An icon drawn as one even line with rounded ends, as in a macOS toolbar. The
 *  line follows the weight of the text around it. A part that must keep its own
 *  width sets `strokeWidth`. */
export function Outline({
  line = LINE,
  children,
  ...props
}: IconProps & { line?: number; children: ReactNode }) {
  return (
    <Icon {...props} viewBox="0 0 24 24">
      <g className={css.Line} style={{ "--line": line } as CSSProperties}>
        {children}
      </g>
    </Icon>
  );
}
