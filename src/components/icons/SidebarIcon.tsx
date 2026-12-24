import { Icon, type IconProps } from "./Icon";

/** A window with a panel down its left edge, as in the macOS Sidebar button. */
export function SidebarIcon(props: IconProps) {
  return (
    <Icon {...props} viewBox="0 0 24 24">
      <g
        fill="none"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <rect x="3" y="4.5" width="18" height="15" rx="3" />
        <path d="M9.5 4.5v15M5.75 8.75h0.5M5.75 12h0.5" />
      </g>
    </Icon>
  );
}
