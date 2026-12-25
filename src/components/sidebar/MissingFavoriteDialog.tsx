import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
} from "@mui/material";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { useContext, useId, useState } from "react";
import type { FavoriteTarget } from "../../favorites";
import { useFavorites } from "../../providers/FavoritesContext";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform } from "../../platform/Platform";
import { errorCode, errorMessage } from "../../platform/errors";
import TopicsContext from "../../providers/TopicsContext";
import FeedsContext from "../../providers/FeedsContext";
import css from "./FavoriteList.module.css";

export default function MissingFavoriteDialog({
  target,
  open,
  onClose,
}: {
  target: FavoriteTarget;
  open: boolean;
  onClose: () => void;
}) {
  const { setFavorite, refreshFavorites } = useFavorites();
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const topics = useContext(TopicsContext);
  const feeds = useContext(FeedsContext);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string>();
  const targetName =
    target.type === "entry"
      ? "article"
      : target.type === "smart-folder"
        ? "Smart Folder"
        : target.type;
  const cannotFind = `We can’t find this ${targetName}.`;
  const titleId = useId();
  const descriptionId = useId();
  const retry = async () => {
    setBusy(true);
    setMessage(undefined);
    const signal = new AbortController().signal;
    try {
      let found = false;
      if (target.type === "site") {
        found = true;
      } else if (target.type === "smart-folder") {
        const results = await platform.listSmartFolders(signal);
        found = results.some((folder) => folder.id === target.id);
      } else if (target.type === "tag") {
        const { tags } = await platform.readTagStatus(signal);
        found = tags.some((tag) => tag.id === target.id);
      } else if (target.type === "topic") {
        // Direct reads preserve errors that the bulk Topic list skips.
        await platform.readTopic(signal, target.id);
        const results = await platform.listTopics(signal);
        topics?.setTopics(results);
        found = results.some((topic) => topic.id === target.id);
      } else if (target.type === "feed") {
        const results = await platform.listFeeds(signal);
        feeds?.setFeeds(results);
        found = results.some((feed) => feed.id === target.id);
      } else {
        await platform.readEntry(signal, target.id);
        await refreshFavorites?.();
        found = true;
      }
      if (found) onClose();
      else setMessage(cannotFind);
    } catch (error) {
      setMessage(
        errorCode(error)?.endsWith(":not-found")
          ? cannotFind
          : errorMessage(error)
      );
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    try {
      await setFavorite(target, false);
      onClose();
    } catch (error) {
      setMessage(errorMessage(error));
      pushError(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <AlertDialog
      open={open}
      onClose={() => {
        if (!busy) onClose();
      }}
      aria-labelledby={titleId}
      aria-describedby={descriptionId}
    >
      <DialogTitle id={titleId}>Favorite Unavailable</DialogTitle>
      <DialogContent>
        <DialogContentText id={descriptionId}>
          {cannotFind} Retry to check again. Removing the favorite leaves the
          target untouched.
        </DialogContentText>
        <DialogContentText className={css.TargetDetails}>
          {target.type}: {target.type === "site" ? target.hostname : target.id}
        </DialogContentText>
        <div role="status" aria-live="polite">
          {busy ? "Working…" : message}
        </div>
      </DialogContent>
      <DialogActions>
        <Button data-testid="close" disabled={busy} onClick={() => onClose()}>
          Close
        </Button>
        <Button
          data-testid="remove-favorite"
          disabled={busy || readOnly}
          onClick={() => void remove()}
        >
          Remove from Favorites
        </Button>
        <Button
          data-testid="retry"
          variant="primary"
          disabled={busy}
          onClick={() => void retry()}
        >
          Retry
        </Button>
      </DialogActions>
    </AlertDialog>
  );
}
