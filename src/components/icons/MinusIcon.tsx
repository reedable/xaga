import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function MinusIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M4.75 12h14.5" />
    </Outline>
  );
}
