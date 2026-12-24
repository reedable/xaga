import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { Entry } from "../../types";
import type { RowContextMenu } from "../sidebar/useRowContextMenu";

/**
 * The context menu of a date heading. The last article above the heading
 * offers the same change to keyboard users as "Mark This and Above as Read".
 */
export function DateGroupContextMenu({
  menu,
  unreadAbove,
  onMarkRead,
}: {
  menu: Pick<RowContextMenu<unknown>, "close" | "menuProps">;
  /** The unread articles above the heading. */
  unreadAbove: Entry["id"][];
  onMarkRead: (ids: Entry["id"][]) => void;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  return (
    <Menu {...menu.menuProps} transitionDuration={animate ? "auto" : 0}>
      <MenuItem
        data-testid="date-group-mark-above-read"
        disabled={readOnly || unreadAbove.length === 0}
        onClick={() => {
          menu.close();
          onMarkRead(unreadAbove);
        }}
      >
        Mark Above as Read
      </MenuItem>
    </Menu>
  );
}
