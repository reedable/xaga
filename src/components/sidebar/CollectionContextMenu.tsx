import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { useId, useState, type ReactNode } from "react";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { PinTarget } from "../../pins";
import ShortcutForm from "../dialogs/ShortcutForm";
import { useShortcutLabel } from "../dialogs/useShortcutLabel";
import { useRowContextMenu } from "./useRowContextMenu";

/** The heading of the dialog that edits each kind of row, with "…". */
const EDIT_LABELS: Partial<Record<PinTarget["type"], string>> = {
  topic: "Edit Topic…",
  feed: "Edit Feed…",
  site: "Site Settings…",
};

/**
 * A Topic, Feed, Site, or History row and its context menu. The menu is a
 * convenience: the Edit button remains the source of every collection action,
 * and no item deletes the collection.
 */
export default function CollectionContextMenu({
  name,
  target,
  onEdit,
  enabled = true,
  children,
}: {
  name: string;
  target: PinTarget;
  /** Absent for a row with nothing to edit. */
  onEdit?: () => void;
  /** False for a row that offers no menu. */
  enabled?: boolean;
  children: ReactNode;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { bind, opened, close, menuProps } = useRowContextMenu();
  const [shortcutDialog, setShortcutDialog] = useState(false);
  const [dialogFocus, setDialogFocus] = useState<HTMLElement | null>(null);
  const titleId = useId();
  const shortcutLabel = useShortcutLabel(name, target);

  return (
    <>
      <div {...bind(undefined, !enabled)}>{children}</div>

      <Menu {...menuProps} transitionDuration={animate ? "auto" : 0}>
        {onEdit && (
          <MenuItem
            data-testid="edit-row-collection"
            onClick={() => {
              // The dialog returns focus to whatever holds it as it opens.
              close();
              onEdit();
            }}
          >
            {EDIT_LABELS[target.type] ?? "Edit…"}
          </MenuItem>
        )}
        <MenuItem
          data-testid="collection-shortcut"
          disabled={readOnly}
          onClick={() => {
            setDialogFocus(opened?.focus ?? null);
            close();
            setShortcutDialog(true);
          }}
        >
          {shortcutLabel.action}
        </MenuItem>
      </Menu>
      <Sheet
        kind="prompt"
        transitionDuration={animate ? undefined : 0}
        open={shortcutDialog}
        onClose={() => setShortcutDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => dialogFocus?.focus() } }}
        aria-labelledby={titleId}
      >
        <ShortcutForm
          name={name}
          target={target}
          titleId={titleId}
          onClose={() => setShortcutDialog(false)}
        />
      </Sheet>
    </>
  );
}
