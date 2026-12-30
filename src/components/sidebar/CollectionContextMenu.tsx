import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { useId, useState, type ReactNode } from "react";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { FavoriteTarget } from "../../favorites";
import type { Collection } from "../../types";
import type { Counted } from "../../utils/collectionCounts";
import FavoriteForm from "../dialogs/FavoriteForm";
import { useFavoriteLabel } from "../dialogs/useFavoriteLabel";
import { useMarkCollectionRead } from "./useMarkCollectionRead";
import { useRowContextMenu } from "./useRowContextMenu";

/** The heading of the dialog that edits each kind of row, with "…". */
const EDIT_LABELS: Partial<Record<FavoriteTarget["type"], string>> = {
  topic: "Edit Topic…",
  feed: "Edit Feed…",
  site: "Site Settings…",
};

/**
 * A Topic, Feed, Site, or History row and its context menu. The menu is a
 * convenience: the Edit button and the ListView footer offer the same actions
 * on the open collection, and no item deletes the collection.
 */
export default function CollectionContextMenu({
  collection,
  target,
  onEdit,
  offerFavorite = true,
  children,
}: {
  collection: Collection & Counted;
  target: FavoriteTarget;
  /** Absent for a row with nothing to edit. */
  onEdit?: () => void;
  /** False while indexing is off, which hides Favorites. */
  offerFavorite?: boolean;
  children: ReactNode;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { bind, opened, close, menuProps } = useRowContextMenu();
  const [favoriteDialog, setFavoriteDialog] = useState(false);
  const [dialogFocus, setDialogFocus] = useState<HTMLElement | null>(null);
  const titleId = useId();
  const favoriteLabel = useFavoriteLabel(collection.title, target);
  const markAllRead = useMarkCollectionRead(collection, close);

  return (
    <>
      <div {...bind(undefined)}>{children}</div>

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
        <MenuItem {...markAllRead} />
        {offerFavorite && (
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
        )}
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
          name={collection.title}
          target={target}
          titleId={titleId}
          readOnly={readOnly}
          onClose={() => setFavoriteDialog(false)}
        />
      </Sheet>
    </>
  );
}
