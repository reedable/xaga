import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function ClockIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="12" cy="12" r="8.75" />
      <path d="M12 6.75V12H8" />
    </Outline>
  );
}
