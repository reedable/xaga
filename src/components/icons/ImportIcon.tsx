import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** An arrow pointing down into a tray. */
export function ImportIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M12 3.75v10.5M8 10.5l4 4 4-4" />
      <path d="M4 14.25v3.5A2.25 2.25 0 0 0 6.25 20h11.5A2.25 2.25 0 0 0 20 17.75v-3.5" />
    </Outline>
  );
}
