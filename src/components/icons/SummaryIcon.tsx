import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Lines of text, the last one short. */
export function SummaryIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M4.5 7.5h15M4.5 12h15M4.5 16.5h9" />
    </Outline>
  );
}
