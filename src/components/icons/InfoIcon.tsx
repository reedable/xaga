import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function InfoIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="12" cy="12" r="8.75" />
      <path d="M10.5 11H12v5.25M10.25 16.25h3.5" />
      <circle cx="12" cy="7.75" r="1.1" fill="currentColor" stroke="none" />
    </Outline>
  );
}
