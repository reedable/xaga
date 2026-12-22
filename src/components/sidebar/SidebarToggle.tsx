import { SvgIcon, type SvgIconProps } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import { useEffect, useRef } from "react";
import { useAppearance } from "../../hooks/useAppearance";
import cx from "../../utils/cx";
import css from "./SidebarFilterControl.module.css";

/** A window with a panel down its left edge, as in the macOS Sidebar button. */
function SidebarIcon(props: SvgIconProps) {
  return (
    <SvgIcon {...props} viewBox="0 0 24 24">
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
    </SvgIcon>
  );
}

/** The Sidebar button group and the List View button group each hold a toggle.
 *  The hidden Sidebar stays mounted, but inert, while it slides away. A press
 *  made from the keyboard hands focus to the toggle that can take it, so focus
 *  does not fall to the page. */
let focusHandoff: { shown: boolean; expires: number } | undefined;
const focusHandoffMs = 2000;

/** Shows and hides the Sidebar. It changes the Show Sidebar preference, as the
 *  View menu item does, and it is pressed while the Sidebar is shown. It takes
 *  the filter control's pressed look so the two read as one set. */
export default function SidebarToggle({ className }: { className?: string }) {
  const { showSidebar, setShowSidebar } = useAppearance();
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const handoff = focusHandoff;
    if (!handoff) return;
    if (handoff.expires < Date.now()) focusHandoff = undefined;
    else if (
      handoff.shown === showSidebar &&
      !button.current?.closest("[inert]")
    ) {
      focusHandoff = undefined;
      button.current?.focus();
    }
  }, [showSidebar]);

  return (
    <IconButton
      ref={button}
      data-testid="sidebar-toggle"
      className={cx(className, css.Trigger, showSidebar && css.Open)}
      size="large"
      title="Show Sidebar"
      aria-label="Show Sidebar"
      aria-pressed={showSidebar}
      onClick={(event) => {
        focusHandoff =
          document.activeElement === event.currentTarget
            ? { shown: !showSidebar, expires: Date.now() + focusHandoffMs }
            : undefined;
        setShowSidebar(!showSidebar);
      }}
    >
      <SidebarIcon fontSize="small" />
    </IconButton>
  );
}
