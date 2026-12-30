import { LinearProgress } from "@mui/material";
import { useContext } from "react";
import { useIndexRebuild } from "../../hooks/useIndexRebuild";
import type { EmbeddingStartupStatus } from "../../platform/Platform";
import { EmbeddingStartupStatusContext } from "../../providers/EmbeddingStartupContext";
import { isSettingUpModel } from "../../utils/isSettingUpModel";
import { IndexRebuildProgress } from "../IndexRebuildProgress";
import css from "./SidebarProgress.module.css";

function ModelSetupProgress({ status }: { status: EmbeddingStartupStatus }) {
  const { state, filename, totalBytes } = status;
  const received = status.bytesReceived ?? 0;
  const downloading = state === "downloading";
  return (
    <>
      {downloading && "Downloading the search model…"}
      {state === "validating" && "Verifying the search model…"}
      {state === "installing" && "Installing the search model…"}
      {state === "initializing" && "Preparing Text Search…"}
      {downloading && (
        // The stage is announced. The bytes change too often for that.
        <span data-testid="model-transfer-progress" aria-live="off">
          {" "}
          {filename} · {received.toLocaleString()} bytes
          {totalBytes != null && ` of ${totalBytes.toLocaleString()}`}
        </span>
      )}
      <LinearProgress
        aria-label="Search model setup progress"
        variant={downloading && totalBytes ? "determinate" : "indeterminate"}
        value={
          totalBytes ? Math.min(100, (received / totalBytes) * 100) : undefined
        }
      />
    </>
  );
}

/** What Xaga is doing in the background, at the bottom of the Sidebar. It shows one
 *  thing at a time: an index rebuild, then the search model, then the saved list. */
export function SidebarProgress({ checkingList }: { checkingList: boolean }) {
  const rebuild = useIndexRebuild();
  const model = useContext(EmbeddingStartupStatusContext);
  if (rebuild.state === "preparing" || rebuild.state === "rows")
    return (
      <div
        role="status"
        data-testid="index-rebuild-notice"
        className={css.Progress}
      >
        <IndexRebuildProgress rebuild={rebuild} />
      </div>
    );
  if (isSettingUpModel(model.state))
    return (
      <div
        role="status"
        data-testid="model-setup-status"
        data-state={model.state}
        className={css.Progress}
      >
        <ModelSetupProgress status={model} />
      </div>
    );
  if (checkingList)
    return (
      <div
        role="status"
        data-testid="list-update-status"
        className={css.Progress}
      >
        Updating…
        <LinearProgress aria-label="List update progress" />
      </div>
    );
  return null;
}
