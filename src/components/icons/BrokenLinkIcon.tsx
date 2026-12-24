import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Two links of a chain with a slash between them. */
export function BrokenLinkIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <g transform="rotate(-45 12 12)">
        <path d="M8.25 15.5H6a3.5 3.5 0 0 1 0-7h2.25M15.75 8.5H18a3.5 3.5 0 0 1 0 7h-2.25" />
        <path d="M12 4.5v15" />
      </g>
    </Outline>
  );
}
