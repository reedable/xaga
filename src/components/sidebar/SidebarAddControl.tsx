import { Add } from "@mui/icons-material";
import { Menu, MenuItem } from "@mui/material";
import { useId, useState } from "react";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { IconButton } from "../controls/IconButton";

/** Something the Sidebar can add, offered in the toolbar's menu and in the
 *  context menu of the section it appears in. */
export type AddAction = { testId: string; label: string; run: () => void };

/** The add actions by the Sidebar section they belong to. */
export type AddActions = Record<"feeds" | "topics" | "favorites", AddAction[]>;

/** The plus button of the Sidebar button group and of the List View button group
 *  that replaces it: a menu of everything the Sidebar can add. */
export default function SidebarAddControl({
  className,
  actions,
}: {
  className?: string;
  actions: AddActions;
}) {
  const menuId = useId();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const readOnly = useLibraryReadOnly();
  const indexing = useEmbeddingStartupState() !== "disabled";
  // Without the index there are only Feeds.
  const offered = indexing
    ? [...actions.feeds, ...actions.topics, ...actions.favorites]
    : actions.feeds;
  const open = !!anchor;

  return (
    <span title={readOnly ? "This library is read-only" : "New"}>
      <IconButton
        data-testid="sidebar-add"
        className={className}
        size="large"
        aria-label="New"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        disabled={readOnly}
        onClick={(event) => setAnchor(event.currentTarget)}
      >
        <Add fontSize="small" />
      </IconButton>
      <Menu
        id={menuId}
        anchorEl={anchor}
        open={open}
        transitionDuration={0}
        onClose={() => setAnchor(null)}
      >
        {offered.map(({ testId, label, run }) => (
          <MenuItem
            key={testId}
            data-testid={testId}
            onClick={() => {
              setAnchor(null);
              run();
            }}
          >
            {label}
          </MenuItem>
        ))}
      </Menu>
    </span>
  );
}
