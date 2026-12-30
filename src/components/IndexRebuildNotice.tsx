import { Snackbar } from "@mui/material";
import { useState, type ReactNode } from "react";
import { useIndexRebuild } from "../hooks/useIndexRebuild";
import type { RebuildState } from "../platform/Platform";
import { Alert } from "./controls/Alert";

/** Reports a build of the index that failed. While one is under way, the Sidebar shows
 *  its progress. Otherwise shows `children`, the search model's notice, which has the
 *  same place in the window. */
export function IndexRebuildNotice({ children }: { children: ReactNode }) {
  const rebuild = useIndexRebuild();
  const [dismissed, setDismissed] = useState<RebuildState>();
  if (rebuild.state === "preparing" || rebuild.state === "rows") return null;
  if (rebuild.state !== "failed" || rebuild === dismissed) return children;
  return (
    <Snackbar open anchorOrigin={{ vertical: "top", horizontal: "center" }}>
      <Alert
        data-testid="index-rebuild-notice"
        notification
        severity="warning"
        onClose={() => setDismissed(rebuild)}
      >
        The library index is incomplete because Xaga didn’t finish building it.
        Rebuild it in Settings → General.
      </Alert>
    </Snackbar>
  );
}
