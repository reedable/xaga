import {
  Box,
  Button,
  DialogActions,
  DialogContent,
  DialogTitle,
} from "@mui/material";
import { useState } from "react";
import type { Tag } from "../../domain";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import ShortcutDestination, {
  useShortcutSelection,
} from "./ShortcutDestination";

/** Chooses where a Tag's shortcut appears; No shortcut removes it. */
export default function TagShortcutForm({
  tag,
  titleId,
  onClose,
}: {
  tag: Tag;
  titleId: string;
  onClose: () => void;
}) {
  const { pushError } = useErrorSink();
  const readOnly = useLibraryReadOnly();
  const target = { type: "tag", id: tag.id } as const;
  const shortcut = useShortcutSelection(target);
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
      <DialogTitle id={titleId}>Shortcut for “{tag.name}”</DialogTitle>
      <DialogContent>
        <Box sx={{ pt: 1 }}>
          <ShortcutDestination
            autoFocus
            value={shortcut.value}
            onChange={shortcut.change}
            disabled={saving || readOnly}
          />
        </Box>
      </DialogContent>
      <DialogActions>
        <Button data-testid="cancel" disabled={saving} onClick={onClose}>
          Cancel
        </Button>
        <Button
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
