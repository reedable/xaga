import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function GlobeIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="12" cy="12" r="8.75" />
      <ellipse cx="12" cy="12" rx="3.9" ry="8.75" />
      <path d="M3.25 12h17.5" />
    </Outline>
  );
}
