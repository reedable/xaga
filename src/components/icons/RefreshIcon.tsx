import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** The reload arrow of Safari's address bar. The arc is centered on the grid, so
 *  the icon can spin in place. */
export function RefreshIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M19.75 12A7.75 7.75 0 1 1 12 4.25h1.5" />
      <path d="m10.75 1.25 3 3-3 3" />
    </Outline>
  );
}
