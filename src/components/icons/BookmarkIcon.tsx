import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A ribbon, as in News. It is filled on a bookmarked article. Its flat top and
 *  notched bottom make it look high, so it is a little lower than the middle. */
export function BookmarkIcon({
  filled,
  ...props
}: IconProps & { filled?: boolean }) {
  return (
    <Outline {...props}>
      <path
        d="M6.5 5.85A1.5 1.5 0 0 1 8 4.35h8a1.5 1.5 0 0 1 1.5 1.5v15L12 16.1l-5.5 4.75Z"
        fill={filled ? "currentColor" : undefined}
      />
    </Outline>
  );
}
