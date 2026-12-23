import { Add } from "@mui/icons-material";
import { Menu, MenuItem } from "@mui/material";
import { useId, useState } from "react";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { IconButton } from "../controls/IconButton";

/** The toolbar's plus button: a menu of everything the Sidebar can add. */
export default function SidebarAddControl({
  className,
  feedsOnly,
  onAddFeed,
  onAddTopic,
  onAddFolder,
  onShowFavorites,
}: {
  className?: string;
  /** Without the index there are only Feeds. */
  feedsOnly: boolean;
  onAddFeed: () => void;
  onAddTopic: () => void;
  onAddFolder: () => void;
  /** Opens the section that a new Smart Folder appears in. */
  onShowFavorites: () => void;
}) {
  const menuId = useId();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const { setEditing } = useSmartFolders();
  const readOnly = useLibraryReadOnly();
  const open = !!anchor;

  const item = (testId: string, label: string, run: () => void) => (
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
  );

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
        {item("add-feed", "New Feed…", onAddFeed)}
        {!feedsOnly && [
          item("add-topic", "New Topic…", onAddTopic),
          item("create-folder", "New Folder…", onAddFolder),
          item("create-smart-folder", "New Smart Folder…", () => {
            setEditing(null);
            onShowFavorites();
          }),
        ]}
      </Menu>
    </span>
  );
}
