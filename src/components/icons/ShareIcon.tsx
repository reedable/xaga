import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function ShareIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M8.5 9.25H7.25A2.25 2.25 0 0 0 5 11.5v7a2.25 2.25 0 0 0 2.25 2.25h9.5A2.25 2.25 0 0 0 19 18.5v-7a2.25 2.25 0 0 0-2.25-2.25H15.5" />
      <path d="M12 14.5V3M8.5 6.25 12 2.75l3.5 3.5" />
    </Outline>
  );
}
