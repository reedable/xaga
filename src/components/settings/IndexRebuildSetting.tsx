import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
} from "@mui/material";
import { useId, useState } from "react";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useIndexRebuild } from "../../hooks/useIndexRebuild";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { usePlatform, type RebuildEstimate } from "../../platform/Platform";
import { approximateDuration } from "../../utils/approximateDuration";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { SettingsRow } from "../controls/SettingsGroup";
import { IndexRebuildProgress } from "../IndexRebuildProgress";

export function IndexRebuildSetting() {
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const startup = useEmbeddingStartupState();
  const rebuild = useIndexRebuild();
  const { pushError } = useErrorSink();
  const id = useId();
  const [confirming, setConfirming] = useState(false);
  const [estimate, setEstimate] = useState<RebuildEstimate>();
  const [pending, setPending] = useState(false);
  const active = rebuild.state !== "idle" && rebuild.state !== "failed";

  async function ask() {
    setPending(true);
    try {
      setEstimate(await platform.estimateIndexRebuild());
      setConfirming(true);
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
    }
  }

  async function start() {
    setConfirming(false);
    setPending(true);
    try {
      await platform.rebuildIndex();
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <SettingsRow
        label="Library index"
        labelId={`${id}-label`}
        descriptionId={`${id}-help`}
        description={
          active ? (
            <IndexRebuildProgress rebuild={rebuild} />
          ) : (
            "Rebuild the index if lists, counts, or search results are wrong or unavailable. Your saved data is not affected."
          )
        }
        error={
          rebuild.state === "failed"
            ? "The last rebuild didn’t finish, so the index is incomplete. Try again."
            : undefined
        }
      >
        <Button
          variant="destructive"
          data-testid="rebuild-index"
          aria-describedby={`${id}-help`}
          disabled={
            readOnly ||
            pending ||
            active ||
            startup === "disabled" ||
            startup === "loading"
          }
          onClick={() => void ask()}
        >
          Rebuild Index…
        </Button>
      </SettingsRow>
      <AlertDialog
        detailed
        open={confirming}
        onClose={() => setConfirming(false)}
        aria-labelledby={`${id}-title`}
        aria-describedby={`${id}-text`}
      >
        <DialogTitle id={`${id}-title`}>Rebuild the library index?</DialogTitle>
        <DialogContent>
          <DialogContentText id={`${id}-text`} component="div">
            Xaga deletes the index and builds a new one from your saved files.
            Your articles, feeds, topics, tags, favorites, annotations, and
            reading history are not affected.
            {estimate && (
              <ol data-testid="index-rebuild-estimate">
                <li>
                  For {approximateDuration(estimate.rowSeconds)}, lists, counts,
                  Topics, Sites, Tags, and Favorites are empty or incomplete.
                </li>
                <li>
                  Then, for {approximateDuration(estimate.vectorSeconds)}, Text
                  Search, related items, and Topics are incomplete.
                </li>
              </ol>
            )}
            These times are approximate. They are based on the{" "}
            {estimate?.records.toLocaleString()} items in this library, and can
            be longer on a slower Mac. If you quit Xaga before the new index is
            complete, Xaga continues the next time you open it.
          </DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfirming(false)}>Cancel</Button>
          <Button
            data-testid="confirm-rebuild-index"
            onClick={() => void start()}
          >
            Rebuild Index
          </Button>
        </DialogActions>
      </AlertDialog>
    </>
  );
}
