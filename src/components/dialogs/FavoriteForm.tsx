import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { Button } from "../controls/Button";
import { DialogForm } from "../controls/DialogForm";
import { useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import type { FavoriteTarget } from "../../favorites";
import { useFavoriteLabel } from "./useFavoriteLabel";
import FavoriteDestination, {
  useFavoriteSelection,
} from "./FavoriteDestination";

/** Chooses where a favorite appears; No favorite removes it. */
export default function FavoriteForm({
  name,
  target,
  titleId,
  readOnly,
  onClose,
}: {
  name: string;
  target: FavoriteTarget;
  titleId: string;
  /** From a component mounted before the form. A disabled field cannot take focus. */
  readOnly: boolean;
  onClose: () => void;
}) {
  const { pushError } = useErrorSink();
  const favorite = useFavoriteSelection(target);
  // Held so that saving does not reword the dialog as it closes.
  const { heading } = useFavoriteLabel(name, target);
  const [title] = useState(heading);
  const [saving, setSaving] = useState(false);
  const submit = async (event: React.SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving || readOnly) return;
    setSaving(true);
    try {
      await favorite.save(target);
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
          <FavoriteDestination
            autoFocus
            value={favorite.value}
            favorited={favorite.favorited}
            onChange={favorite.change}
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
          data-testid="save-favorite"
          type="submit"
          disabled={saving || readOnly}
        >
          Save
        </Button>
      </DialogActions>
    </form>
  );
}
