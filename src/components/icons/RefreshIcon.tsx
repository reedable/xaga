import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** The reload arrow of Safari's address bar. From the top of the circle, the
 *  line runs straight to the arrowhead. The circle is lower than the middle, to
 *  leave room for the arrowhead, but not so low that it sinks below the icons
 *  beside it. */
export function RefreshIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M18.5 12.96A6.5 6.5 0 1 1 12 6.46h3.2" />
      <path d="m12.1 3.36 3.1 3.1-3.1 3.1" />
    </Outline>
  );
}
