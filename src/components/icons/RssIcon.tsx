import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function RssIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M5 11a8 8 0 0 1 8 8M5 4.75A14.25 14.25 0 0 1 19.25 19" />
      <circle cx="6.4" cy="17.6" r="1.9" fill="currentColor" stroke="none" />
    </Outline>
  );
}
