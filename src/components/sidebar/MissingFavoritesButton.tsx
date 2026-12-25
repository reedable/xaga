import { DialogActions, DialogTitle, List } from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { IconButton } from "../controls/IconButton";
import { BrokenLinkIcon } from "../icons/BrokenLinkIcon";
import { useState } from "react";
import { favoriteKey, type FavoriteTarget } from "../../favorites";
import MissingFavorite from "./MissingFavorite";

export default function MissingFavoritesButton({
  targets,
}: {
  targets: FavoriteTarget[];
}) {
  const [open, setOpen] = useState(false);
  if (!targets.length) return null;
  return (
    <>
      <IconButton
        title="Unavailable favorites"
        aria-label={`Unavailable favorites (${targets.length})`}
        onClick={() => setOpen(true)}
        size="small"
      >
        <BrokenLinkIcon small />
      </IconButton>

      <Sheet
        kind="report"
        open={open}
        onClose={() => setOpen(false)}
        aria-labelledby="missing-favorites-title"
      >
        <DialogTitle id="missing-favorites-title">
          Unavailable Favorites
        </DialogTitle>
        <List>
          {targets.map((target) => (
            <MissingFavorite key={favoriteKey(target)} target={target} />
          ))}
        </List>
        <DialogActions>
          <Button data-testid="close" onClick={() => setOpen(false)}>
            Close
          </Button>
        </DialogActions>
      </Sheet>
    </>
  );
}
