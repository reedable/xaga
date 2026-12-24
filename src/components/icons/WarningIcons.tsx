import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** An exclamation mark, from `top` down to its dot at `dot`. */
function Mark({ top, dot }: { top: number; dot: number }) {
  return (
    <>
      <path d={`M12 ${top}V${dot - 3.25}`} />
      <circle cx="12" cy={dot} r="1.1" fill="currentColor" stroke="none" />
    </>
  );
}

export function WarningTriangleIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M10.6 4.9 3.3 17.6A1.6 1.6 0 0 0 4.7 20h14.6a1.6 1.6 0 0 0 1.4-2.4L13.4 4.9a1.6 1.6 0 0 0-2.8 0Z" />
      <Mark top={9.5} dot={16.5} />
    </Outline>
  );
}

export function WarningCircleIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <circle cx="12" cy="12" r="8.75" />
      <Mark top={7.5} dot={15.9} />
    </Outline>
  );
}
