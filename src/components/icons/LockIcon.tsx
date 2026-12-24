import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function LockIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <rect x="5.25" y="10.5" width="13.5" height="10" rx="2.25" />
      <path d="M8 10.5V7.25a4 4 0 0 1 8 0v3.25" />
    </Outline>
  );
}
