import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A bookmark, as in Safari. It is filled on a bookmarked article. */
export function StarIcon({
  filled,
  ...props
}: IconProps & { filled?: boolean }) {
  return (
    <Outline {...props}>
      <path
        d="M12 3.7l2.35 5.96 6.4.4-4.95 4.08 1.61 6.2L12 16.9l-5.41 3.44 1.61-6.2-4.95-4.08 6.4-.4Z"
        fill={filled ? "currentColor" : undefined}
      />
    </Outline>
  );
}
