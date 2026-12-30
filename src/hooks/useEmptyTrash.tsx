import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { AlertDialog } from "../components/controls/AlertDialog";
import { Button } from "../components/controls/Button";
import { useState } from "react";
import { announceTrashEmptied } from "../events/trash";
import { useErrorSink } from "./useErrorSink";
import { usePlatform } from "../platform/Platform";

/** Asks for confirmation, then deletes the articles in Trash. Render `dialog`. */
export function useEmptyTrash({
  readOnly,
  onDeleted,
}: {
  readOnly: boolean;
  onDeleted: (ids: string[]) => void;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [confirmed, setConfirmed] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const prepare = async () => {
    setBusy(true);
    try {
      const entries = await platform.listTrashedEntries(
        new AbortController().signal
      );
      setConfirmed(entries.map((entry) => entry.id));
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    if (!confirmed?.length) return;
    setBusy(true);
    try {
      const deleted = await platform.emptyTrash(confirmed);
      announceTrashEmptied(deleted);
      onDeleted(deleted);
      setConfirmed(null);
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };
  const dialog = (
    <AlertDialog
      open={confirmed !== null}
      onClose={() => {
        if (!busy) setConfirmed(null);
      }}
      aria-labelledby="empty-trash-title"
    >
      <DialogTitle id="empty-trash-title">Empty Trash?</DialogTitle>
      <DialogContent>
        {confirmed?.length
          ? `${confirmed.length === 1 ? "1 article, its annotations, and its" : `${confirmed.length} articles, their annotations, and their`} reading history will be permanently deleted. The rest of your library will stay. You can’t undo this action.`
          : "Trash is empty."}
      </DialogContent>
      <DialogActions>
        <Button disabled={busy} onClick={() => setConfirmed(null)}>
          Cancel
        </Button>
        <Button
          data-testid="confirm-empty-trash"
          disabled={readOnly || busy || !confirmed?.length}
          onClick={remove}
        >
          Empty Trash
        </Button>
      </DialogActions>
    </AlertDialog>
  );
  return { prepare, busy, dialog };
}
