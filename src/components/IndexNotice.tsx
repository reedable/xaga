import { LinearProgress } from "@mui/material";
import type { IndexProblem } from "../hooks/useIndexProblem";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import type { EmbeddingStartupState } from "../platform/Platform";
import cx from "../utils/cx";
import { Alert, type AlertSeverity } from "./controls/Alert";
import { Button } from "./controls/Button";
import css from "./IndexNotice.module.css";

const severities: Record<IndexProblem, AlertSeverity> = {
  preparing: "info",
  not_built: "info",
  failed: "error",
  incomplete: "info",
};

const needsDownload = (model: EmbeddingStartupState) =>
  model === "missing" ||
  model === "download_failed" ||
  model === "download_busy";

function describeNotBuilt(model: EmbeddingStartupState, readOnly: boolean) {
  if (readOnly)
    return "This library has no index. Open it with write access so that Xaga can build one.";
  if (needsDownload(model))
    return "This library has no index. Download the search model so that Xaga can build one.";
  if (model === "unavailable")
    return "This library has no index, and Xaga can’t build one until the search model starts. Restart Xaga to retry.";
  return "This library has no index yet. Xaga builds one when the search model is ready.";
}

function describeFailed(model: EmbeddingStartupState, readOnly: boolean) {
  const next = readOnly
    ? "To rebuild the index, open the library with write access."
    : needsDownload(model)
      ? "If that doesn’t help, download the search model, then rebuild the index in Settings → General."
      : "If that doesn’t help, rebuild the index in Settings → General.";
  return `The library index is unavailable. Your saved articles are not affected. Restart Xaga to retry. ${next}`;
}

/** Says why the index cannot serve a view, and what the user can do about it. */
export function IndexProblemText({ problem }: { problem: IndexProblem }) {
  const model = useEmbeddingStartupState();
  const readOnly = useLibraryReadOnly();
  switch (problem) {
    case "preparing":
      return "Preparing the library index…";
    case "incomplete":
      return "Xaga hasn’t finished building the library index, so some items may be missing.";
    case "not_built":
      return describeNotBuilt(model, readOnly);
    case "failed":
      return describeFailed(model, readOnly);
  }
}

/** The state of the index, in place of or above the content of a view that needs it. */
export function IndexNotice({
  problem,
  className,
}: {
  problem: IndexProblem;
  className?: string;
}) {
  return (
    <Alert
      // Several views can show this at once, so it does not interrupt.
      role="status"
      data-testid="index-notice"
      data-problem={problem}
      severity={severities[problem]}
      className={cx(css.Notice, className)}
    >
      <IndexProblemText problem={problem} />
      {problem === "preparing" && (
        <LinearProgress
          aria-label="Library index progress"
          sx={{
            display: "none",
            marginTop: "0.25rem",
            "@media (prefers-reduced-motion: no-preference)": {
              display: "block",
            },
          }}
        />
      )}
    </Alert>
  );
}

/** A read that failed in a view, which keeps the results it already shows. */
export function ReadErrorNotice({
  subject,
  onRetry,
  className,
}: {
  /** What could not be read, such as “this list”. */
  subject: string;
  onRetry: () => void;
  className?: string;
}) {
  return (
    <Alert
      role="status"
      data-testid="read-error"
      severity="error"
      className={cx(css.Notice, className)}
      action={
        <Button size="small" data-testid="retry-read" onClick={onRetry}>
          Retry
        </Button>
      }
    >
      Xaga couldn’t load {subject}. Your saved data is not affected.
    </Alert>
  );
}
