import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { Button } from "../controls/Button";
import { DialogForm } from "../controls/DialogForm";
import { useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { PinTarget } from "../../pins";
import { useShortcutLabel } from "./useShortcutLabel";
import ShortcutDestination, {
  useShortcutSelection,
} from "./ShortcutDestination";

/** Chooses where a shortcut appears; No shortcut removes it. */
export default function ShortcutForm({
  name,
  target,
  titleId,
  onClose,
}: {
  name: string;
  target: PinTarget;
  titleId: string;
  onClose: () => void;
}) {
  const { pushError } = useErrorSink();
  const readOnly = useLibraryReadOnly();
  const shortcut = useShortcutSelection(target);
  // Held so that saving does not reword the dialog as it closes.
  const { heading } = useShortcutLabel(name, target);
  const [title] = useState(heading);
  const [saving, setSaving] = useState(false);
  const submit = async (event: React.SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving || readOnly) return;
    setSaving(true);
    try {
      await shortcut.save(target);
      onClose();
    } catch (error) {
      pushError(error);
    } finally {
      setSaving(false);
    }
  };
  return (
    <form onSubmit={(event) => void submit(event)}>
      <DialogTitle id={titleId}>{title}</DialogTitle>
      <DialogContent>
        <DialogForm>
          <ShortcutDestination
            autoFocus
            value={shortcut.value}
            favorited={shortcut.favorited}
            onChange={shortcut.change}
            disabled={saving || readOnly}
          />
        </DialogForm>
      </DialogContent>
      <DialogActions>
        <Button data-testid="cancel" disabled={saving} onClick={onClose}>
          Cancel
        </Button>
        <Button
          variant="primary"
          data-testid="save-shortcut"
          type="submit"
          disabled={saving || readOnly}
        >
          Save
        </Button>
      </DialogActions>
    </form>
  );
}
