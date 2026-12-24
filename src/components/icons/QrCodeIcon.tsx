import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

const FINDERS = [
  [3.75, 3.75],
  [14.25, 3.75],
  [3.75, 14.25],
];
const MODULES = [
  [13.4, 13.4],
  [18.7, 13.4],
  [16.05, 16.05],
  [13.4, 18.7],
  [18.7, 18.7],
];

/** The three corner squares of a QR code, and a few modules in the fourth. */
export function QrCodeIcon(props: IconProps) {
  return (
    <Outline {...props}>
      {FINDERS.map(([x, y]) => (
        <rect key={`${x} ${y}`} x={x} y={y} width="6" height="6" rx="1.25" />
      ))}
      <g fill="currentColor" stroke="none">
        {FINDERS.map(([x, y]) => (
          <rect
            key={`${x} ${y}`}
            x={x + 2.1}
            y={y + 2.1}
            width="1.8"
            height="1.8"
            rx="0.3"
          />
        ))}
        {MODULES.map(([x, y]) => (
          <rect
            key={`${x} ${y}`}
            x={x}
            y={y}
            width="2.4"
            height="2.4"
            rx="0.4"
          />
        ))}
      </g>
    </Outline>
  );
}
