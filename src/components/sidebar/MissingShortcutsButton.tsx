import { DialogActions, DialogTitle, List } from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { IconButton } from "../controls/IconButton";
import { BrokenLinkIcon } from "../icons/BrokenLinkIcon";
import { useState } from "react";
import { pinKey, type PinTarget } from "../../pins";
import MissingShortcut from "./MissingShortcut";

export default function MissingShortcutsButton({
  targets,
}: {
  targets: PinTarget[];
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
        aria-labelledby="missing-shortcuts-title"
      >
        <DialogTitle id="missing-shortcuts-title">
          Unavailable Favorites
        </DialogTitle>
        <List>
          {targets.map((target) => (
            <MissingShortcut key={pinKey(target)} target={target} />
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
