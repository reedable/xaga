import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** An arrow that leaves its window. */
export function OpenInBrowserIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M11 5.25H7A2.25 2.25 0 0 0 4.75 7.5V17A2.25 2.25 0 0 0 7 19.25h9.5A2.25 2.25 0 0 0 18.75 17v-4" />
      <path d="M14.5 3.75h5.75V9.5M20 4l-8.5 8.5" />
    </Outline>
  );
}
