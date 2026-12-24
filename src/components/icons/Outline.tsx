import type { ReactNode } from "react";
import { Icon, type IconProps } from "./Icon";

/** The line of every outline icon, on a 24-unit grid. */
export const LINE = 1.75;

/** An icon drawn as one even line with rounded ends, as in a macOS toolbar. */
export function Outline({
  children,
  ...props
}: IconProps & { children: ReactNode }) {
  return (
    <Icon {...props} viewBox="0 0 24 24">
      <g
        fill="none"
        stroke="currentColor"
        strokeWidth={LINE}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {children}
      </g>
    </Icon>
  );
}
