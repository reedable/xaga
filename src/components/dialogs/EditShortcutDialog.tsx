import {
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { DialogForm, FormRow } from "../controls/DialogForm";
import { useEffect, useRef, useState, type SubmitEvent } from "react";
import ShortcutDestination, {
  useShortcutSelection,
} from "./ShortcutDestination";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { errorMessage } from "../../platform/errors";
import { pinKey, type PinTarget } from "../../pins";

/**
 * A collection with nothing to edit but where it appears in Favorites: its
 * name is shown read-only beside the Favorite destination.
 */
export default function EditShortcutDialog({
  collection,
  title,
  nameLabel,
  onClose,
}: {
  /** Null while the dialog is closed. */
  collection: { name: string; target: PinTarget } | null;
  title: string;
  nameLabel: string;
  onClose: () => void;
}) {
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const target = collection?.target;
  const targetKey = target && pinKey(target);
  const shortcut = useShortcutSelection(target);
  const resetShortcut = shortcut.reset;
  const [saveError, setSaveError] = useState<string>();
  const [saving, setSaving] = useState(false);
  const inFlight = useRef(false);
  useEffect(() => {
    resetShortcut();
    setSaveError(undefined);
  }, [targetKey, resetShortcut]);
  const submit = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!target || readOnly || inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    setSaveError(undefined);
    try {
      await shortcut.save(target);
      onClose();
    } catch (error) {
      setSaveError(errorMessage(error));
      pushError(error);
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  };
  return (
    <Sheet
      kind="editor"
      open={collection !== null}
      onClose={() => {
        if (!saving) onClose();
      }}
    >
      <form onSubmit={submit}>
        <DialogTitle>{title}</DialogTitle>
        <DialogContent>
          <DialogForm>
            <FormRow label={nameLabel}>
              {({ id }) => (
                <TextField
                  id={id}
                  value={collection?.name ?? ""}
                  fullWidth
                  slotProps={{ input: { readOnly: true } }}
                />
              )}
            </FormRow>
            {saveError && <Alert severity="error">{saveError}</Alert>}
            <ShortcutDestination
              value={shortcut.value}
              favorited={shortcut.favorited}
              onChange={shortcut.change}
              disabled={readOnly || saving}
            />
          </DialogForm>
        </DialogContent>
        <DialogActions>
          <Button data-testid="cancel" onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button
            data-testid="save"
            type="submit"
            variant="primary"
            disabled={readOnly || saving}
          >
            Save
          </Button>
        </DialogActions>
      </form>
    </Sheet>
  );
}
