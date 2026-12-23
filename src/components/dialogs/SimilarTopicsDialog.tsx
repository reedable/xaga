import { useId } from "react";
import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  List,
  ListItem,
  ListItemButton,
  ListItemText,
} from "@mui/material";
import { AlertDialog } from "../controls/AlertDialog";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import type { Topic } from "../../types";

export default function SimilarTopicsDialog({
  matches,
  onOpenTopic,
  onDismiss,
  onConfirm,
}: {
  matches: Topic[] | null;
  onOpenTopic: (topic: Topic) => void;
  onDismiss: () => void;
  onConfirm: () => void;
}) {
  const titleId = useId();

  const dialog = {
    "data-testid": "similar-topics-warning",
    open: true,
    onClose: onDismiss,
    "aria-labelledby": titleId,
  };
  const content = (
    <>
      <DialogTitle id={titleId}>
        {matches ? "Similar Topics" : "Similarity check unavailable"}
      </DialogTitle>
      <DialogContent>
        <DialogContentText>
          {matches
            ? "Open a similar Topic, revise your draft, or create a new Topic."
            : "Xaga couldn’t check for similar Topics. You can still create this Topic."}
        </DialogContentText>
        {matches && (
          <List aria-labelledby={titleId}>
            {matches.map((topic) => (
              <ListItem key={topic.id} disablePadding>
                <ListItemButton
                  component="button"
                  type="button"
                  data-testid="open-similar-topic"
                  onClick={() => onOpenTopic(topic)}
                >
                  <ListItemText
                    primary={topic.title}
                    secondary={topic.summary}
                  />
                </ListItemButton>
              </ListItem>
            ))}
          </List>
        )}
      </DialogContent>
      <DialogActions>
        <Button data-testid="revise-topic" onClick={onDismiss} autoFocus>
          Revise draft
        </Button>
        <Button
          data-testid="create-topic-anyway"
          onClick={onConfirm}
          variant="primary"
        >
          Create anyway
        </Button>
      </DialogActions>
    </>
  );
  // Without matches there is only a message.
  return matches ? (
    <Sheet kind="report" {...dialog}>
      {content}
    </Sheet>
  ) : (
    <AlertDialog {...dialog}>{content}</AlertDialog>
  );
}
