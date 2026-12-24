import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A window with a list down its left edge, as in Safari's Sidebar button. */
export function SidebarIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <rect x="1.2" y="3.9" width="21.6" height="16.2" rx="3" />
      <path d="M8.7 3.9v16.2" />
      <path d="M3.9 7.9h2.4M3.9 10.5h2.4M3.9 13.1h2.4" strokeWidth="1.2" />
    </Outline>
  );
}
