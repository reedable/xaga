import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function AddIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M12 4.75v14.5M4.75 12h14.5" />
    </Outline>
  );
}
