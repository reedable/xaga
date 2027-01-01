import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Arrows to two corners, as on a window's full-screen button. */
export function FullscreenIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M13.75 4.5h5.75v5.75M19.5 4.5l-6 6M10.25 19.5H4.5v-5.75M4.5 19.5l6-6" />
    </Outline>
  );
}
