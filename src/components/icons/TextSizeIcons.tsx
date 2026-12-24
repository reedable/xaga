import type { IconProps } from "./Icon";
import { LINE, Outline } from "./Outline";

const LETTER = "M5.75 19 12 5l6.25 14M8 14h8";
const SMALLER = 0.64;

export function LargerTextIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d={LETTER} />
    </Outline>
  );
}

/** The letter of `LargerTextIcon`, smaller but with a line as thick. */
export function SmallerTextIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path
        d={LETTER}
        transform={`translate(12 12) scale(${SMALLER}) translate(-12 -12)`}
        strokeWidth={LINE / SMALLER}
      />
    </Outline>
  );
}
