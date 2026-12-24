import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Closes a panel or removes a row. `ClearIcon` empties a text field. */
export function CloseIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="m6.25 6.25 11.5 11.5M17.75 6.25l-11.5 11.5" />
    </Outline>
  );
}
