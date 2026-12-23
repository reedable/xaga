import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { Sheet } from "./controls/Sheet";
import { useRef, useState, type ReactNode } from "react";
import type { Tag } from "../domain";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { useTags } from "../providers/TagsContext";
import ShortcutForm from "./dialogs/ShortcutForm";
import { useShortcutLabel } from "./dialogs/useShortcutLabel";
import { EditTagDialogs } from "./EditTagDialogs";
import {
  useRowContextMenu,
  type RowContextMenu,
} from "./sidebar/useRowContextMenu";

/** A Tag's row with its context menu. */
export function TagContextMenu({
  tag,
  children,
}: {
  tag: Tag;
  children: ReactNode;
}) {
  const rowMenu = useRowContextMenu();
  return (
    <>
      <div {...rowMenu.bind(undefined)}>{children}</div>
      <TagActions tag={tag} rowMenu={rowMenu} />
    </>
  );
}

/**
 * A Tag's context menu and its dialogs. The menu opens from the context menu
 * of the Tag's row, which `rowMenu` manages.
 */
export function TagActions({
  tag,
  rowMenu,
  offerFavorite = true,
}: {
  tag: Tag;
  rowMenu: Pick<RowContextMenu<unknown>, "opened" | "close" | "menuProps">;
  /** False where the user is tagging rather than arranging the Sidebar. */
  offerFavorite?: boolean;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { renaming = [], deleting = [], merging = [] } = useTags();
  const rowFocus = useRef<HTMLElement | null>(null);
  /** Closes the menu, remembering where focus returns after a dialog. */
  const closeMenu = () => {
    rowFocus.current = rowMenu.opened?.focus ?? null;
    rowMenu.close();
  };
  const returnFocus = () => rowFocus.current?.focus();
  const [editOpen, setEditOpen] = useState(false);
  const [shortcutDialog, setShortcutDialog] = useState(false);
  const shortcutLabel = useShortcutLabel(tag.title, {
    type: "tag",
    id: tag.id,
  });
  const isDeleting = deleting.includes(tag.id);
  const isMerging = merging.some((merge) =>
    [merge.sourceId, merge.destinationId].includes(tag.id)
  );
  const busy = renaming.includes(tag.id) || isDeleting || isMerging;
  return (
    <>
      <Menu
        transitionDuration={animate ? "auto" : 0}
        {...rowMenu.menuProps}
        onClick={(event) => event.stopPropagation()}
      >
        <MenuItem
          data-testid="edit-tag"
          disabled={readOnly || busy}
          onClick={() => {
            closeMenu();
            setEditOpen(true);
          }}
        >
          {isMerging
            ? `Merging “${tag.title}”…`
            : renaming.includes(tag.id)
              ? `Renaming “${tag.title}”…`
              : isDeleting
                ? `Deleting “${tag.title}”…`
                : `Edit “${tag.title}”`}
        </MenuItem>
        {offerFavorite && (
          <MenuItem
            data-testid="tag-shortcut"
            disabled={readOnly || isDeleting || isMerging}
            onClick={() => {
              closeMenu();
              setShortcutDialog(true);
            }}
          >
            {shortcutLabel}
          </MenuItem>
        )}
      </Menu>
      <Sheet
        kind="prompt"
        transitionDuration={animate ? undefined : 0}
        open={shortcutDialog}
        onClose={() => setShortcutDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => returnFocus() } }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`shortcut-${tag.id}`}
      >
        <ShortcutForm
          name={tag.title}
          target={{ type: "tag", id: tag.id }}
          titleId={`shortcut-${tag.id}`}
          onClose={() => setShortcutDialog(false)}
        />
      </Sheet>
      <EditTagDialogs
        tag={tag}
        open={editOpen}
        onClose={() => setEditOpen(false)}
        onExited={() => returnFocus()}
      />
    </>
  );
}
