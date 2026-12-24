import { SvgIcon, type SvgIconProps } from "@mui/material";

// Every chevron here is one of these two, moved or turned. An icon's size comes
// from its font size, so a new size needs no new icon.
const UP = "m7.5 14 4.5-4 4.5 4";
const DOWN = "m7.5 10 4.5 4 4.5-4";

type ChevronProps = SvgIconProps & {
  /** A lighter line, for a chevron drawn large, as on Safari's Back button. */
  thin?: boolean;
};

function Chevrons({
  up,
  down,
  turn,
  thin,
  ...props
}: ChevronProps & { up?: boolean; down?: boolean; turn?: string }) {
  // Together, they move apart by the same distance from the center.
  const offset = up && down ? 4.5 : 0;
  return (
    <SvgIcon {...props} viewBox="0 0 24 24">
      <g
        transform={turn}
        fill="none"
        stroke="currentColor"
        strokeWidth={thin ? 1.2 : 2}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {up && <path d={UP} transform={`translate(0 ${-offset})`} />}
        {down && <path d={DOWN} transform={`translate(0 ${offset})`} />}
      </g>
    </SvgIcon>
  );
}

export function UpChevron(props: SvgIconProps) {
  return <Chevrons {...props} up />;
}

/** The macOS pull-down button's indicator: a menu that opens below its button. */
export function DownChevron(props: SvgIconProps) {
  return <Chevrons {...props} down />;
}

/** Forward, and the disclosure indicator of a closed group. Turned a quarter clockwise when
 *  the group opens, it is `DownChevron`. */
export function RightChevron(props: ChevronProps) {
  return <Chevrons {...props} down turn="rotate(-90 12 12)" />;
}

export function LeftChevron(props: ChevronProps) {
  return <Chevrons {...props} down turn="rotate(90 12 12)" />;
}

/** The macOS pop-up button's indicator: a choice among values, not a menu of
 *  actions, which uses `DownChevron`. */
export function UpDownChevron(props: SvgIconProps) {
  return <Chevrons {...props} up down />;
}
