import {
  DialogActions,
  DialogContent,
  DialogTitle,
  Typography,
} from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { useId } from "react";
import type { FeedRefreshFailure } from "../../types";
import { feedText } from "../../text/displayText";
import css from "./FeedRefreshFailuresDialog.module.css";

export default function FeedRefreshFailuresDialog({
  failures,
  onClose,
}: {
  failures: readonly FeedRefreshFailure[];
  onClose: () => void;
}) {
  const titleId = useId();
  return (
    <Sheet
      kind="report"
      open
      transitionDuration={0}
      slotProps={{
        backdrop: { transitionDuration: 0 },
        paper: { className: css.Paper },
      }}
      onClose={onClose}
      aria-labelledby={titleId}
    >
      <DialogTitle id={titleId}>Feeds Not Refreshed</DialogTitle>
      <DialogContent className={css.Content}>
        <ul className={css.Failures}>
          {failures.map((failure) => (
            <li key={failure.id} data-feed-id={failure.id}>
              <Typography component="h3" variant="subtitle2">
                {feedText(failure.title)}
              </Typography>
              <Typography className={css.Reason} variant="inherit">
                {failure.message}
              </Typography>
            </li>
          ))}
        </ul>
      </DialogContent>
      <DialogActions>
        <Button data-testid="close-feed-failures" onClick={onClose}>
          Close
        </Button>
      </DialogActions>
    </Sheet>
  );
}
