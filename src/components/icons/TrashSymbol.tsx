import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A trash can with a handle and three slats. The slats are thinner, so they stay
 *  apart at the size of a Sidebar row. */
export function TrashSymbol(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M4.75 6.75h14.5M9 6.5V5.25a1.5 1.5 0 0 1 1.5-1.5h3a1.5 1.5 0 0 1 1.5 1.5V6.5" />
      <path d="m6.25 6.75.75 11.9a1.75 1.75 0 0 0 1.75 1.6h6.5a1.75 1.75 0 0 0 1.75-1.6l.75-11.9" />
      <path d="m9.6 10 .25 7M12 10v7M14.4 10l-.25 7" strokeWidth="1.1" />
    </Outline>
  );
}
