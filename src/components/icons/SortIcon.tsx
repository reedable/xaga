import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** An arrow up beside an arrow down, as in Passwords and Finder. */
export function SortIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M7.75 19.25V4.75M4.25 8.25l3.5-3.5 3.5 3.5" />
      <path d="M16.25 4.75v14.5M12.75 15.75l3.5 3.5 3.5-3.5" />
    </Outline>
  );
}
