import {
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { errorCode, errorMessage } from "../../platform/errors";
import { useFavorites } from "../../providers/FavoritesContext";
import { Button } from "../controls/Button";
import { DialogForm, FormRow } from "../controls/DialogForm";
import { Sheet } from "../controls/Sheet";

/** The folder being renamed, or a new one when it has no ID. */
export type FolderDraft = {
  id?: string;
  /** The containing folder of a new one; null for the top level of Favorites. */
  parent: string | null;
  title: string;
};

/** Creates or renames a Favorites folder. It is open while it has a draft. */
export default function FolderDialog({
  draft,
  onChange,
}: {
  draft: FolderDraft | undefined;
  onChange: (draft: FolderDraft | undefined) => void;
}) {
  const { organizeFavorites } = useFavorites();
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const [busy, setBusy] = useState(false);
  const [conflict, setConflict] = useState<string>();

  function change(next: FolderDraft | undefined) {
    setConflict(undefined);
    onChange(next);
  }

  async function save() {
    const title = draft?.title.trim();
    if (!draft || !title || busy || readOnly) return;
    setBusy(true);
    setConflict(undefined);
    try {
      await organizeFavorites(
        draft.id
          ? { action: "renameGroup", id: draft.id, title }
          : {
              action: "createGroup",
              id: crypto.randomUUID(),
              title,
              parent: draft.parent,
            }
      );
      change(undefined);
    } catch (error) {
      if (errorCode(error) === "favorites:duplicate-group-path")
        setConflict(errorMessage(error));
      else pushError(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Sheet
      kind="prompt"
      open={!!draft}
      onClose={() => !busy && change(undefined)}
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <DialogTitle>
          {draft?.id ? "Rename Folder" : "Create Folder"}
        </DialogTitle>
        <DialogContent>
          <DialogForm>
            <FormRow label="Title">
              {({ id }) => (
                <TextField
                  id={id}
                  autoFocus
                  name="group-title"
                  value={draft?.title ?? ""}
                  disabled={busy}
                  onChange={(event) =>
                    draft && change({ ...draft, title: event.target.value })
                  }
                />
              )}
            </FormRow>
            {draft && conflict && <Alert severity="error">{conflict}</Alert>}
          </DialogForm>
        </DialogContent>
        <DialogActions>
          <Button
            data-testid="cancel"
            onClick={() => change(undefined)}
            disabled={busy}
          >
            Cancel
          </Button>
          <Button
            variant="primary"
            data-testid="save"
            type="submit"
            disabled={readOnly || busy || !draft?.title.trim()}
          >
            {draft?.id ? "Save" : "Create Folder"}
          </Button>
        </DialogActions>
      </form>
    </Sheet>
  );
}
