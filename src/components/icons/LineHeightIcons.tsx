import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Three lines of text, `gap` apart, beside an arrow as tall as they are. */
function LineHeight({ gap, ...props }: IconProps & { gap: number }) {
  const top = 12 - gap;
  const bottom = 12 + gap;
  return (
    <Outline {...props}>
      <path d={`M10.75 ${top}h10M10.75 12h10M10.75 ${bottom}h6`} />
      <path
        d={`M5 ${top}V${bottom}M2.75 ${top + 2.25} 5 ${top}l2.25 2.25M2.75 ${bottom - 2.25} 5 ${bottom}l2.25-2.25`}
      />
    </Outline>
  );
}

export function TighterLinesIcon(props: IconProps) {
  return <LineHeight {...props} gap={4.25} />;
}

export function LooserLinesIcon(props: IconProps) {
  return <LineHeight {...props} gap={7.25} />;
}
