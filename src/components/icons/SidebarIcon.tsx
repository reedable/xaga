import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A window with a panel down its left edge, as in the macOS Sidebar button. */
export function SidebarIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <rect x="3" y="4.5" width="18" height="15" rx="3" />
      <path d="M9.5 4.5v15M5.75 8.75h0.5M5.75 12h0.5" />
    </Outline>
  );
}
