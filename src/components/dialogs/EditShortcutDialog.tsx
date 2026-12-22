import {
  Alert,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
} from "@mui/material";
import { Button } from "../controls/Button";
import { useEffect, useRef, useState, type SubmitEvent } from "react";
import ShortcutDestination, {
  useShortcutSelection,
} from "./ShortcutDestination";
import { usePins } from "../../providers/PinsContext";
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
  const { setPin } = usePins();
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
  const remove = async () => {
    if (!target || readOnly || inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    setSaveError(undefined);
    try {
      await setPin(target, false);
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
    <Dialog
      open={collection !== null}
      onClose={() => {
        if (!saving) onClose();
      }}
      fullWidth
      maxWidth="sm"
    >
      <form onSubmit={submit}>
        <DialogTitle>{title}</DialogTitle>
        <DialogContent
          sx={{
            display: "flex",
            flexDirection: "column",
            gap: 2,
            pt: "1rem !important",
          }}
        >
          <TextField
            label={nameLabel}
            value={collection?.name ?? ""}
            fullWidth
            slotProps={{ input: { readOnly: true } }}
          />
          {saveError && <Alert severity="error">{saveError}</Alert>}
          <ShortcutDestination
            value={shortcut.value}
            onChange={shortcut.change}
            disabled={readOnly || saving}
          />
        </DialogContent>
        <DialogActions>
          {shortcut.favorited && (
            <Button
              data-testid="remove-favorite"
              color="error"
              sx={{ mr: "auto" }}
              disabled={readOnly || saving}
              onClick={() => void remove()}
            >
              Remove from Favorites
            </Button>
          )}
          <Button data-testid="cancel" onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button
            data-testid="save"
            type="submit"
            variant="contained"
            disabled={readOnly || saving}
          >
            Save
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
