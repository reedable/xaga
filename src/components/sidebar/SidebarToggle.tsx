import { IconButton } from "../controls/IconButton";
import { SidebarIcon } from "../icons/SidebarIcon";
import { useEffect, useRef } from "react";
import { useAppearance } from "../../hooks/useAppearance";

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
      // The group may still be opening, and scrolling it would shift its buttons.
      button.current?.focus({ preventScroll: true });
    }
  }, [showSidebar]);

  return (
    <IconButton
      ref={button}
      data-testid="sidebar-toggle"
      className={className}
      selected={showSidebar}
      size="large"
      title="Sidebar"
      aria-label="Sidebar"
      aria-pressed={showSidebar}
      onClick={(event) => {
        focusHandoff =
          document.activeElement === event.currentTarget
            ? { shown: !showSidebar, expires: Date.now() + focusHandoffMs }
            : undefined;
        setShowSidebar(!showSidebar);
      }}
    >
      <SidebarIcon small />
    </IconButton>
  );
}
