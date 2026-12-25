import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { useId, useState, type ReactNode } from "react";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { FavoriteTarget } from "../../favorites";
import FavoriteForm from "../dialogs/FavoriteForm";
import { useFavoriteLabel } from "../dialogs/useFavoriteLabel";
import { useRowContextMenu } from "./useRowContextMenu";

/** The heading of the dialog that edits each kind of row, with "…". */
const EDIT_LABELS: Partial<Record<FavoriteTarget["type"], string>> = {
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
  target: FavoriteTarget;
  /** Absent for a row with nothing to edit. */
  onEdit?: () => void;
  /** False for a row that offers no menu. */
  enabled?: boolean;
  children: ReactNode;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { bind, opened, close, menuProps } = useRowContextMenu();
  const [favoriteDialog, setFavoriteDialog] = useState(false);
  const [dialogFocus, setDialogFocus] = useState<HTMLElement | null>(null);
  const titleId = useId();
  const favoriteLabel = useFavoriteLabel(name, target);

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
          data-testid="collection-favorite"
          disabled={readOnly}
          onClick={() => {
            setDialogFocus(opened?.focus ?? null);
            close();
            setFavoriteDialog(true);
          }}
        >
          {favoriteLabel.action}
        </MenuItem>
      </Menu>
      <Sheet
        kind="prompt"
        transitionDuration={animate ? undefined : 0}
        open={favoriteDialog}
        onClose={() => setFavoriteDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => dialogFocus?.focus() } }}
        aria-labelledby={titleId}
      >
        <FavoriteForm
          name={name}
          target={target}
          titleId={titleId}
          onClose={() => setFavoriteDialog(false)}
        />
      </Sheet>
    </>
  );
}
