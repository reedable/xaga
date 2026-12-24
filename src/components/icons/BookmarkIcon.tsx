import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A ribbon, as in News. It is filled on a bookmarked article. */
export function BookmarkIcon({
  filled,
  ...props
}: IconProps & { filled?: boolean }) {
  return (
    <Outline {...props}>
      <path
        d="M6.5 5.25A1.5 1.5 0 0 1 8 3.75h8a1.5 1.5 0 0 1 1.5 1.5v15L12 15.5l-5.5 4.75Z"
        fill={filled ? "currentColor" : undefined}
      />
    </Outline>
  );
}
