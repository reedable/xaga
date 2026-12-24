import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** The unread mark. In a menu, it is filled to mark as read, and empty to mark as unread. */
export function CircleIcon({
  filled,
  ...props
}: IconProps & { filled?: boolean }) {
  return (
    <Outline {...props}>
      <circle
        cx="12"
        cy="12"
        r="8.75"
        fill={filled ? "currentColor" : undefined}
      />
    </Outline>
  );
}
