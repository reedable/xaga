/* oxlint-disable react/only-export-components -- shared destination control and its selection helpers */
import { Box } from "@mui/material";
import { useCallback, useState } from "react";
import { errorMessage, isAppError, type AppError } from "../../platform/errors";
import { useFavorites } from "../../providers/FavoritesContext";
import Dropdown from "../Dropdown";
import { Button } from "../controls/Button";
import { FormHelp, FormRow } from "../controls/DialogForm";
import {
  listFavoriteDestinations,
  favoriteKey,
  type FavoriteNode,
  type FavoriteTarget,
} from "../../favorites";

const noFavorite = "none";
export const topLevel = "root";

function favoriteLocation(
  nodes: FavoriteNode[],
  target: FavoriteTarget
): string {
  const key = favoriteKey(target);
  const find = (
    children: FavoriteNode[],
    location: string
  ): string | undefined => {
    for (const node of children) {
      if (node.type === "group") {
        const found = find(node.children, `group:${node.id}`);
        if (found !== undefined) return found;
      } else if (favoriteKey(node) === key) {
        return location;
      }
    }
  };
  return find(nodes, topLevel) ?? noFavorite;
}

export function favoritePlacement(selection: string, moveExisting: boolean) {
  return {
    parent: selection === topLevel ? null : selection.slice("group:".length),
    moveExisting,
  };
}

export function favoriteSaveError(
  entity: "Feed" | "Topic",
  error: unknown
): AppError {
  return {
    code: "app:error",
    message: `The ${entity} was saved. Its favorite could not be saved. ${errorMessage(error)}`,
    detail: isAppError(error) ? error.detail : "",
  };
}

export function useFavoriteSelection(target?: FavoriteTarget) {
  const { tree, setFavorite, organizeFavorites } = useFavorites();
  const current = target ? favoriteLocation(tree, target) : noFavorite;
  const [edit, setEdit] = useState<{ initial: string; value: string }>();
  const reset = useCallback(() => setEdit(undefined), []);
  return {
    value: edit?.value ?? current,
    /** Whether the collection is in Favorites now, before any edit. */
    favorited: current !== noFavorite,
    change(value: string) {
      setEdit((previous) => ({ initial: previous?.initial ?? current, value }));
    },
    reset,
    async save(savedTarget: FavoriteTarget) {
      if (!edit || edit.value === edit.initial) return;
      if (edit.value === noFavorite) await setFavorite(savedTarget, false);
      else if (savedTarget.type === "smart-folder")
        // A Smart Folder exists only in Favorites, so it moves and is never added.
        await organizeFavorites({
          action: "move",
          node: savedTarget,
          parent: favoritePlacement(edit.value, true).parent,
        });
      else
        await setFavorite(
          savedTarget,
          true,
          favoritePlacement(edit.value, true)
        );
    },
  };
}

/** Where a collection or article appears in Favorites. While it is a favorite,
 *  a button below offers to remove it, which takes effect on Save as any other
 *  choice here does. */
export default function FavoriteDestination({
  value,
  favorited = false,
  onChange,
  disabled,
  allowNone = true,
  autoFocus = false,
}: {
  value: string;
  /** Whether it is in Favorites now, before any edit. Leave it out where
   *  removing the favorite is not offered. */
  favorited?: boolean;
  onChange: (value: string) => void;
  disabled?: boolean;
  allowNone?: boolean;
  autoFocus?: boolean;
}) {
  const { tree } = useFavorites();
  const groups = listFavoriteDestinations(tree);
  return (
    <FormRow label="Favorite destination" startsGroup>
      {({ id }) => (
        <>
          <Dropdown
            native
            autoFocus={autoFocus}
            value={value}
            onChange={(event) => onChange(event.target.value)}
            disabled={disabled}
            inputProps={{
              id,
              "data-testid": "favorite-location",
              "aria-describedby":
                favorited && value === noFavorite ? `${id}-help` : undefined,
            }}
          >
            {allowNone && <option value={noFavorite}>No Favorite</option>}
            <option value={topLevel}>Top Level</option>
            {value.startsWith("group:") &&
              !groups.some(({ id }) => `group:${id}` === value) && (
                <option value={value} disabled>
                  Folder Unavailable
                </option>
              )}
            {groups.map(({ id, title }) => (
              <option key={id} value={`group:${id}`}>
                {title}
              </option>
            ))}
          </Dropdown>
          {favorited && (
            // One height for both, so that the form does not move.
            <Box
              sx={{
                alignItems: "center",
                display: "flex",
                minHeight: "1.5rem",
              }}
            >
              {value === noFavorite ? (
                <FormHelp id={`${id}-help`}>
                  Save to remove it from Favorites.
                </FormHelp>
              ) : (
                <Button
                  data-testid="remove-favorite"
                  disabled={disabled}
                  onClick={() => {
                    onChange(noFavorite);
                    // The button gives way to the note, so focus moves on.
                    document.getElementById(id)?.focus();
                  }}
                >
                  Remove from Favorites
                </Button>
              )}
            </Box>
          )}
        </>
      )}
    </FormRow>
  );
}
