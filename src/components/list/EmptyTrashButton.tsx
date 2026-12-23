import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { useState } from "react";
import { announceTrashEmptied } from "../../events/trash";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform } from "../../platform/Platform";

export function EmptyTrashButton({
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
  return (
    <>
      <Button
        data-testid="empty-trash"
        variant="destructive"
        disabled={readOnly || busy}
        onClick={prepare}
      >
        Empty Trash
      </Button>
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
            ? `${confirmed.length} ${confirmed.length === 1 ? "article" : "articles"} and their annotations will be permanently deleted.`
            : "Trash is empty."}
        </DialogContent>
        <DialogActions>
          <Button disabled={busy} onClick={() => setConfirmed(null)}>
            Cancel
          </Button>
          <Button
            data-testid="confirm-empty-trash"
            variant="destructive"
            disabled={readOnly || busy || !confirmed?.length}
            onClick={remove}
          >
            Empty Trash
          </Button>
        </DialogActions>
      </AlertDialog>
    </>
  );
}
