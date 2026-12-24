import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function SearchIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="10.5" cy="10.5" r="6.25" />
      <path d="m15.1 15.1 5.15 5.15" />
    </Outline>
  );
}
