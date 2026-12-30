import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { Sheet } from "./controls/Sheet";
import { useRef, useState, type ReactNode } from "react";
import type { Tag } from "../domain";
import type { Counted } from "../utils/collectionCounts";
import { useErrorSink } from "../hooks/useErrorSink";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { usePlatform } from "../platform/Platform";
import { useTags } from "../providers/TagsContext";
import FavoriteForm from "./dialogs/FavoriteForm";
import { useFavoriteLabel } from "./dialogs/useFavoriteLabel";
import { EditTagDialogs } from "./EditTagDialogs";
import { useMarkCollectionRead } from "./sidebar/useMarkCollectionRead";
import {
  useRowContextMenu,
  type RowContextMenu,
} from "./sidebar/useRowContextMenu";

/** A Tag's row with its context menu. */
export function TagContextMenu({
  tag,
  counted,
  children,
}: {
  tag: Tag;
  counted: Counted;
  children: ReactNode;
}) {
  const rowMenu = useRowContextMenu();
  return (
    <>
      <div {...rowMenu.bind(undefined)}>{children}</div>
      <TagActions tag={tag} counted={counted} rowMenu={rowMenu} />
    </>
  );
}

/**
 * A Tag's context menu and its dialogs. The menu opens from the context menu
 * of the Tag's row, which `rowMenu` manages.
 */
export function TagActions({
  tag,
  counted,
  rowMenu,
  offerFavorite = true,
}: {
  tag: Tag;
  /** The counts of the Tag's Sidebar row. Absent outside the Sidebar. */
  counted?: Counted;
  rowMenu: Pick<RowContextMenu<unknown>, "opened" | "close" | "menuProps">;
  /** False where the user is tagging rather than arranging the Sidebar. */
  offerFavorite?: boolean;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { renaming = [], deleting = [], merging = [] } = useTags();
  const rowFocus = useRef<HTMLElement | null>(null);
  /** Closes the menu, remembering where focus returns after a dialog. */
  const closeMenu = () => {
    rowFocus.current = rowMenu.opened?.focus ?? null;
    rowMenu.close();
  };
  const markAllRead = useMarkCollectionRead({ ...counted, ...tag }, closeMenu);
  const returnFocus = () => rowFocus.current?.focus();
  const [editOpen, setEditOpen] = useState(false);
  const [favoriteDialog, setFavoriteDialog] = useState(false);
  const favoriteLabel = useFavoriteLabel(tag.title, {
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
            ? "Merging…"
            : renaming.includes(tag.id)
              ? "Renaming…"
              : isDeleting
                ? "Deleting…"
                : "Edit Tag…"}
        </MenuItem>
        {counted && (
          <MenuItem
            {...markAllRead}
            disabled={markAllRead.disabled || isDeleting}
          />
        )}
        <MenuItem
          data-testid="export-tag"
          disabled={isDeleting}
          onClick={() => {
            closeMenu();
            platform.exportTaggedArticles(tag.id).catch(pushError);
          }}
        >
          Export Articles…
        </MenuItem>
        {offerFavorite && (
          <MenuItem
            data-testid="tag-favorite"
            disabled={readOnly || isDeleting || isMerging}
            onClick={() => {
              closeMenu();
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
        slotProps={{ transition: { onExited: () => returnFocus() } }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`favorite-${tag.id}`}
      >
        <FavoriteForm
          name={tag.title}
          target={{ type: "tag", id: tag.id }}
          titleId={`favorite-${tag.id}`}
          readOnly={readOnly}
          onClose={() => setFavoriteDialog(false)}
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
