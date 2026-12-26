import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  type DialogProps,
} from "@mui/material";
import { useId, type ReactNode } from "react";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";

type DeletedKind = "Feed" | "Topic" | "Tag" | "Folder" | "Smart Folder";

/** What stays after the record is gone, and what else goes with it. */
const REMAINS: Record<DeletedKind, string> = {
  Feed: "Its list of items will be deleted. Its articles will stay in your library.",
  Topic: "Its articles and annotations will stay in your library.",
  Tag: "It will be removed from its articles and annotations, which will stay in your library.",
  Folder: "Any items in it will stay in Favorites.",
  "Smart Folder":
    "The articles and annotations it lists will stay in your library.",
};

/**
 * Asks before deleting a record. No button is the default, so Return does not
 * confirm, and the delete button is not red, because the user chose to delete.
 * See docs/conventions/interface/destructive_actions.md.
 */
export default function DeleteAlert({
  kind,
  name,
  busy,
  disabled = false,
  onCancel,
  onDelete,
  children,
  ...props
}: {
  kind: DeletedKind;
  name: string;
  busy: boolean;
  disabled?: boolean;
  onCancel: () => void;
  onDelete: () => void;
  /** Further consequences of this deletion. */
  children?: ReactNode;
} & Omit<DialogProps, "children" | "onClose">) {
  const id = useId();
  const label = kind === "Tag" || kind === "Folder" ? kind.toLowerCase() : kind;
  return (
    <AlertDialog
      {...props}
      onClose={() => !busy && onCancel()}
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-description`}
    >
      <DialogTitle id={`${id}-title`}>
        Delete the {label} “{name}”?
      </DialogTitle>
      <DialogContent>
        <DialogContentText id={`${id}-description`}>
          {REMAINS[kind]} You can’t undo this action.
        </DialogContentText>
        {children}
      </DialogContent>
      <DialogActions>
        <Button data-testid="cancel" disabled={busy} onClick={onCancel}>
          Cancel
        </Button>
        <Button
          data-testid="confirm-delete"
          disabled={busy || disabled}
          onClick={onDelete}
        >
          Delete {kind}
        </Button>
      </DialogActions>
    </AlertDialog>
  );
}
