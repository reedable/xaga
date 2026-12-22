import { MoreVert } from "@mui/icons-material";
import { Dialog, Menu, MenuItem, useMediaQuery } from "@mui/material";
import { IconButton } from "./controls/IconButton";
import { useRef, useState } from "react";
import type { Tag } from "../domain";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { useTags } from "../providers/TagsContext";
import ShortcutForm from "./dialogs/ShortcutForm";
import { useShortcutLabel } from "./dialogs/useShortcutLabel";
import { EditTagDialogs } from "./EditTagDialogs";
import css from "./TagActions.module.css";

export function TagActions({ tag }: { tag: Tag }) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { renaming = [], deleting = [], merging = [] } = useTags();
  const trigger = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [editOpen, setEditOpen] = useState(false);
  const [shortcutDialog, setShortcutDialog] = useState(false);
  const shortcutLabel = useShortcutLabel(tag.name, {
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
      <IconButton
        title={`Actions for ${tag.name}`}
        ref={trigger}
        size="small"
        className={css.Trigger}
        data-tag-action
        data-row-action
        aria-label={`Actions for ${tag.name}`}
        aria-haspopup="menu"
        aria-expanded={!!anchor}
        onMouseDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          setAnchor(event.currentTarget);
        }}
      >
        <MoreVert fontSize="small" />
      </IconButton>

      <Menu
        transitionDuration={animate ? "auto" : 0}
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        onClick={(event) => event.stopPropagation()}
      >
        <MenuItem
          data-testid="edit-tag"
          disabled={readOnly || busy}
          onClick={() => {
            setAnchor(null);
            setEditOpen(true);
          }}
        >
          {isMerging
            ? `Merging “${tag.name}”…`
            : renaming.includes(tag.id)
              ? `Renaming “${tag.name}”…`
              : isDeleting
                ? `Deleting “${tag.name}”…`
                : `Edit “${tag.name}”`}
        </MenuItem>
        <MenuItem
          data-testid="tag-shortcut"
          disabled={readOnly || isDeleting || isMerging}
          onClick={() => {
            setAnchor(null);
            setShortcutDialog(true);
          }}
        >
          {shortcutLabel}
        </MenuItem>
      </Menu>
      <Dialog
        transitionDuration={animate ? undefined : 0}
        open={shortcutDialog}
        onClose={() => setShortcutDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => trigger.current?.focus() } }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`shortcut-${tag.id}`}
      >
        <ShortcutForm
          name={tag.name}
          target={{ type: "tag", id: tag.id }}
          titleId={`shortcut-${tag.id}`}
          onClose={() => setShortcutDialog(false)}
        />
      </Dialog>
      <EditTagDialogs
        tag={tag}
        open={editOpen}
        onClose={() => setEditOpen(false)}
        onExited={() => trigger.current?.focus()}
      />
    </>
  );
}
