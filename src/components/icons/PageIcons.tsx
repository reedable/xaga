import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** The text on a page keeps a fine line, so that it stays apart when small. */
const TEXT = 1.3;

/** One article. */
export function PageIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M13 3.25H7.75A2.25 2.25 0 0 0 5.5 5.5v13a2.25 2.25 0 0 0 2.25 2.25h8.5a2.25 2.25 0 0 0 2.25-2.25V8.75ZM13 3.25v4a1.5 1.5 0 0 0 1.5 1.5h4" />
      <path d="M8.9 13h6.2M8.9 16.5h6.2" strokeWidth={TEXT} />
    </Outline>
  );
}

/** A stack of articles. It has two lines of text and a clear gap between the pages,
 *  so that they stay apart at the size of a Sidebar row. */
export function PagesIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <g transform="translate(0 1.5) skewY(-8)">
        <rect x="3" y="4.25" width="12.75" height="16" rx="2" />
        <path d="M6.5 9.5h5.75M6.5 14h5.75" strokeWidth={TEXT} />
      </g>
      <path d="M20.25 5.5v12.75A2.25 2.25 0 0 1 18 20.5h-1.5" />
    </Outline>
  );
}
