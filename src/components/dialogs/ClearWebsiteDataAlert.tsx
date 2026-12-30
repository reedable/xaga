import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
} from "@mui/material";
import { useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform } from "../../platform/Platform";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";

/** Asks before clearing website data, which relaunches Xaga unless clearing fails. */
export function ClearWebsiteDataAlert({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [pending, setPending] = useState(false);

  async function clear() {
    setPending(true);
    try {
      await platform.clearWebviewHistory();
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
      onClose();
    }
  }

  return (
    <AlertDialog open={open} onClose={() => !pending && onClose()}>
      <DialogTitle>Clear website data?</DialogTitle>
      <DialogContent>
        <DialogContentText>
          Cookies and other data from every website you visited in Xaga will be
          deleted, including the websites in Keep website sessions. Those
          websites will stay in that list, but you may need to sign in to them
          again. Your library and Xaga’s settings will stay. You can’t undo this
          action. Xaga will relaunch to finish clearing.
        </DialogContentText>
      </DialogContent>
      <DialogActions>
        <Button data-testid="cancel" disabled={pending} onClick={onClose}>
          Cancel
        </Button>
        <Button
          data-testid="confirm-clear-website-data"
          disabled={pending}
          onClick={() => void clear()}
        >
          Clear and Relaunch
        </Button>
      </DialogActions>
    </AlertDialog>
  );
}
