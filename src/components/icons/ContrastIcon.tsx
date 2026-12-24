import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function ContrastIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="12" cy="12" r="8.75" />
      <path
        d="M12 3.25a8.75 8.75 0 0 1 0 17.5Z"
        fill="currentColor"
        stroke="none"
      />
    </Outline>
  );
}
