import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  LinearProgress,
  Snackbar,
} from "@mui/material";
import { Alert } from "./controls/Alert";
import { AlertDialog } from "./controls/AlertDialog";
import { Button } from "./controls/Button";
import { useContext, useEffect, useId, useState } from "react";
import { type EmbeddingStartupState, usePlatform } from "../platform/Platform";

import ArticleDiagnosticsDialog from "./dialogs/ArticleDiagnosticsDialog";
import { EmbeddingStartupStatusContext } from "../providers/EmbeddingStartupContext";
import { useIndexStatus } from "../providers/IndexStatusContext";
import { IndexProblemText } from "./IndexNotice";

const invalidDetails = {
  invalid_removed:
    "Xaga deleted the damaged file. Reopen Xaga to choose whether to download the model.",
  invalid_busy:
    "Another Xaga process holds the account lock. Close the other process and reopen Xaga.",
  invalid_replaced:
    "The file passed its second check and was kept. Reopen Xaga to check the installed model again.",
  invalid_retained:
    "Xaga could not confirm that it deleted the damaged file. Reopen Xaga to check the installed model again.",
};

export function ModelDownloadControl({
  state,
}: {
  state: EmbeddingStartupState;
}) {
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const [declined, setDeclined] = useState(false);
  const status = useContext(EmbeddingStartupStatusContext);
  const titleId = useId();
  const descriptionId = useId();
  const [diagnosticsOpen, setDiagnosticsOpen] = useState(false);
  const [showLaunchPrompt, setShowLaunchPrompt] = useState(false);
  const [showConfirmation, setShowConfirmation] = useState(false);
  const [pending, setPending] = useState(false);
  const [actionFailed, setActionFailed] = useState(false);
  const indexStatus = useIndexStatus();
  const [dismissed, setDismissed] = useState<typeof indexStatus>();

  useEffect(() => {
    if (state !== "missing") return;
    let cancelled = false;
    void platform
      .getModelDownloadPrompt()
      .then((enabled) => {
        if (!cancelled) setShowLaunchPrompt(enabled);
      })
      .catch(() => {
        if (!cancelled) setActionFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [platform, state]);

  if (
    state === "invalid_removed" ||
    state === "invalid_busy" ||
    state === "invalid_retained" ||
    state === "invalid_replaced"
  ) {
    return (
      <AlertDialog
        open
        aria-labelledby={titleId}
        aria-describedby={descriptionId}
      >
        <DialogTitle id={titleId}>
          Search model verification failed.
        </DialogTitle>
        <DialogContent>
          <DialogContentText id={descriptionId}>
            An installed model file did not match its expected checksum.{" "}
            {invalidDetails[state]}
          </DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button variant="primary" onClick={() => void platform.quitApp()}>
            Quit Xaga
          </Button>
        </DialogActions>
      </AlertDialog>
    );
  }

  const canDownload =
    state === "missing" ||
    state === "download_failed" ||
    state === "download_busy";
  const working =
    state === "downloading" ||
    state === "validating" ||
    state === "installing" ||
    state === "initializing";
  const failed = state === "unavailable";
  const total = status.totalBytes;
  const received = status.bytesReceived ?? 0;
  // Without the index, Text Search cannot start either. That is one cause, so report the
  // index and not the model. A model to download has its own action, so it comes first.
  const indexProblem =
    indexStatus?.state === "failed" ||
    (indexStatus?.state === "not_built" && readOnly && failed)
      ? indexStatus.state
      : undefined;
  if (indexProblem && !canDownload && !working)
    return indexStatus === dismissed ? null : (
      <Snackbar open anchorOrigin={{ vertical: "top", horizontal: "center" }}>
        <Alert
          data-testid="index-unavailable"
          data-problem={indexProblem}
          notification
          severity={indexProblem === "failed" ? "error" : "info"}
          onClose={() => setDismissed(indexStatus)}
        >
          <IndexProblemText problem={indexProblem} />
        </Alert>
      </Snackbar>
    );
  if (!canDownload && !working && !failed) return null;

  const dismiss = async () => {
    setActionFailed(false);
    setPending(true);
    try {
      if (!readOnly) await platform.setDocumentIndexing(false);
      if (readOnly) setDeclined(true);
      setShowLaunchPrompt(false);
      setShowConfirmation(false);
    } catch {
      setActionFailed(true);
    } finally {
      setPending(false);
    }
  };

  const download = async () => {
    setPending(true);
    setActionFailed(false);
    try {
      await platform.requestModelDownload();
      setShowLaunchPrompt(false);
      setShowConfirmation(false);
    } catch {
      setActionFailed(true);
    } finally {
      setPending(false);
    }
  };

  return (
    <>
      {status.diagnosticId && (
        <ArticleDiagnosticsDialog
          open={diagnosticsOpen}
          diagnosticId={status.diagnosticId}
          onClose={() => setDiagnosticsOpen(false)}
        />
      )}
      <Snackbar open anchorOrigin={{ vertical: "top", horizontal: "center" }}>
        <Alert
          data-testid="model-setup-status"
          data-state={state}
          notification
          severity={
            state === "download_failed" || state === "download_busy" || failed
              ? "warning"
              : "info"
          }
          action={
            canDownload && (
              <Button
                size="small"
                data-testid="open-model-download"
                onClick={() => setShowConfirmation(true)}
              >
                {state === "missing" ? "Download Model" : "Retry"}
              </Button>
            )
          }
        >
          {state === "missing" &&
            "The search model is missing. Text Search is unavailable."}
          {state === "download_failed" &&
            "The search model download failed. You can retry when ready."}
          {state === "download_busy" &&
            "Another Xaga process holds the account lock. Retry when it is available."}
          {state === "downloading" && "Downloading the search model…"}
          {state === "validating" && "Verifying the search model…"}
          {state === "installing" && "Installing the search model…"}
          {failed &&
            "Xaga couldn’t start the search model. Text Search is unavailable, and changes you save reach the index after the model starts. Restart Xaga to retry. If that doesn’t help, rebuild the library index in Settings → General."}
          {(state === "download_failed" || failed) && status.error && (
            <details>
              <summary>Details</summary>
              <p>{status.error}</p>
              {status.diagnosticId && (
                <Button
                  data-testid="model-diagnostics"
                  onClick={() => setDiagnosticsOpen(true)}
                >
                  Download Diagnostics
                </Button>
              )}
            </details>
          )}
          {state === "downloading" && (
            <span data-testid="model-transfer-progress">
              {" "}
              {status.filename} · {received.toLocaleString()} bytes
              {total != null && ` of ${total.toLocaleString()}`}
            </span>
          )}
          {state === "initializing" && "Preparing Text Search…"}
          {working && (
            <LinearProgress
              aria-label="Search model setup progress"
              variant={
                state === "downloading" && total
                  ? "determinate"
                  : "indeterminate"
              }
              value={
                total ? Math.min(100, (received / total) * 100) : undefined
              }
              sx={{
                display: "none",
                "@media (prefers-reduced-motion: no-preference)": {
                  display: "block",
                },
              }}
            />
          )}
        </Alert>
      </Snackbar>
      <AlertDialog
        detailed
        open={
          canDownload && ((showLaunchPrompt && !declined) || showConfirmation)
        }
        aria-labelledby={titleId}
        aria-describedby={descriptionId}
      >
        <DialogTitle id={titleId}>Download the search model?</DialogTitle>
        <DialogContent>
          <DialogContentText id={descriptionId}>
            Xaga downloads approximately 91 MB from Hugging Face. Hugging Face
            receives your IP address and can see when you try to download. The
            model runs on this Mac and enables semantic search, related items,
            and relevance ranking. Indexing uses computation and makes browsing
            faster.{" "}
            {readOnly
              ? "You can decline this download and keep the saved library preference."
              : "If you turn indexing off for this library, browsing reads saved files and can take longer. Text Search, Topics, Sites, Tags, Favorites, and the Inspector are unavailable."}
          </DialogContentText>
          {actionFailed && (
            <Alert severity="error">
              Xaga couldn’t apply your choice. Try again.
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button
            disabled={pending}
            data-testid="decline-model-download"
            onClick={() => void dismiss()}
          >
            {readOnly ? "Not Now" : "Turn Off Indexing"}
          </Button>
          <Button
            variant="primary"
            disabled={pending}
            data-testid="confirm-model-download"
            onClick={() => void download()}
          >
            Download
          </Button>
        </DialogActions>
      </AlertDialog>
    </>
  );
}
