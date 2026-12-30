import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
} from "@mui/material";
import { useId, useState } from "react";
import { AlertDialog } from "../components/controls/AlertDialog";
import { Button } from "../components/controls/Button";
import { announceImportedCleared } from "../events/imported";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "./useErrorSink";

/** What the alert says about the articles it clears and those the filter hides. */
function describe(listed: number, hidden: number) {
  if (!listed)
    return hidden
      ? "No imported articles match the current filter."
      : "No imported articles.";
  const cleared =
    listed === 1
      ? "1 article will be removed from Imported. It will stay in your library, with its read status, tags, bookmark, comment, and annotations."
      : `${listed.toLocaleString()} articles will be removed from Imported. They will stay in your library, with their read status, tags, bookmarks, comments, and annotations.`;
  const kept =
    hidden &&
    `${hidden.toLocaleString()} ${hidden === 1 ? "article" : "articles"} hidden by the current filter will stay in Imported.`;
  return [cleared, kept, "You can’t undo this action."]
    .filter(Boolean)
    .join(" ");
}

/** Asks for confirmation, then takes the listed articles out of Imported. Render `dialog`. */
export function useClearImported({
  readOnly,
  listIds,
}: {
  readOnly: boolean;
  /** Reads the articles that the current filter lists in Imported. */
  listIds: () => string[] | Promise<string[]>;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [found, setFound] = useState<{ ids: string[]; hidden: number }>({
    ids: [],
    hidden: 0,
  });
  const [busy, setBusy] = useState(false);
  const prepare = async () => {
    setBusy(true);
    try {
      const listed = new Set(await listIds());
      const imported = await platform.listImportedEntries(
        new AbortController().signal,
        "all"
      );
      // An open list can show an article that has since been moved to Trash.
      const ids = imported
        .map(({ entry }) => entry.id)
        .filter((entryId) => listed.has(entryId));
      setFound({ ids, hidden: imported.length - ids.length });
      setOpen(true);
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };
  const clear = async () => {
    setBusy(true);
    try {
      const failures = await platform.clearImported(found.ids);
      failures.forEach((failure) => pushError(failure));
      const failed = new Set(failures.map(({ target }) => target));
      announceImportedCleared(found.ids.filter((entry) => !failed.has(entry)));
      setOpen(false);
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };
  const dialog = (
    <AlertDialog
      open={open}
      onClose={() => {
        if (!busy) setOpen(false);
      }}
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-text`}
    >
      <DialogTitle id={`${id}-title`}>Clear all imported?</DialogTitle>
      <DialogContent>
        <DialogContentText id={`${id}-text`}>
          {describe(found.ids.length, found.hidden)}
        </DialogContentText>
      </DialogContent>
      <DialogActions>
        <Button disabled={busy} onClick={() => setOpen(false)}>
          Cancel
        </Button>
        <Button
          data-testid="confirm-clear-imported"
          disabled={readOnly || busy || !found.ids.length}
          onClick={() => void clear()}
        >
          Clear All Imported
        </Button>
      </DialogActions>
    </AlertDialog>
  );
  return { prepare, busy, dialog };
}
