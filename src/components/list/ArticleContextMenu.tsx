import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import { useId, useState } from "react";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { Entry } from "../../types";
import { displayTitle } from "../../text/displayText";
import { Sheet } from "../controls/Sheet";
import FavoriteForm from "../dialogs/FavoriteForm";
import { useFavoriteLabel } from "../dialogs/useFavoriteLabel";
import type { RowContextMenu } from "../sidebar/useRowContextMenu";

/**
 * The context menu of an article in the ListView, and its Favorites dialog.
 * `entry` stays the last article the menu opened for, so that the menu keeps
 * its labels while it closes.
 */
export function ArticleContextMenu({
  entry,
  menu,
  unreadThroughEntry,
  onMarkRead,
  onMarkUnread,
}: {
  entry: Entry;
  menu: Pick<RowContextMenu<Entry>, "opened" | "close" | "menuProps">;
  /** The unread articles from the top of the list through this one. */
  unreadThroughEntry: Entry["id"][];
  onMarkRead: (ids: Entry["id"][]) => void;
  onMarkUnread: (id: Entry["id"]) => void;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const [favoriteDialog, setFavoriteDialog] = useState(false);
  const [dialogFocus, setDialogFocus] = useState<HTMLElement | null>(null);
  const titleId = useId();
  const target = { type: "entry", id: entry.id } as const;
  const title = displayTitle(entry);
  const favoriteLabel = useFavoriteLabel(title, target);

  return (
    <>
      <Menu {...menu.menuProps} transitionDuration={animate ? "auto" : 0}>
        <MenuItem
          data-testid="article-toggle-read"
          disabled={readOnly}
          onClick={() => {
            menu.close();
            if (entry.isUnread) onMarkRead([entry.id]);
            else onMarkUnread(entry.id);
          }}
        >
          {entry.isUnread ? "Mark as Read" : "Mark as Unread"}
        </MenuItem>
        <MenuItem
          data-testid="article-mark-through-read"
          disabled={readOnly || unreadThroughEntry.length === 0}
          onClick={() => {
            menu.close();
            onMarkRead(unreadThroughEntry);
          }}
        >
          Mark This and Above as Read
        </MenuItem>
        {indexing && (
          <MenuItem
            data-testid="article-favorite"
            disabled={readOnly}
            onClick={() => {
              setDialogFocus(menu.opened?.focus ?? null);
              menu.close();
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
        open={indexing && favoriteDialog}
        onClose={() => setFavoriteDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => dialogFocus?.focus() } }}
        aria-labelledby={titleId}
      >
        <FavoriteForm
          name={title}
          target={target}
          titleId={titleId}
          onClose={() => setFavoriteDialog(false)}
        />
      </Sheet>
    </>
  );
}
