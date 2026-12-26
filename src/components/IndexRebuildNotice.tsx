import { Snackbar } from "@mui/material";
import { useState, type ReactNode } from "react";
import { useIndexRebuild } from "../hooks/useIndexRebuild";
import type { RebuildState } from "../platform/Platform";
import { Alert } from "./controls/Alert";
import { IndexRebuildProgress } from "./IndexRebuildProgress";

/** Explains incomplete lists and counts in the main window while a build fills them,
 *  and reports a build that failed. Otherwise shows `children`, the search model's notice,
 *  which has the same place in the window. */
export function IndexRebuildNotice({ children }: { children: ReactNode }) {
  const rebuild = useIndexRebuild();
  const [dismissed, setDismissed] = useState<RebuildState>();
  const failed = rebuild.state === "failed" && rebuild !== dismissed;
  if (!failed && rebuild.state !== "preparing" && rebuild.state !== "rows")
    return children;
  return (
    <Snackbar open anchorOrigin={{ vertical: "top", horizontal: "center" }}>
      {failed ? (
        <Alert
          data-testid="index-rebuild-notice"
          notification
          severity="warning"
          onClose={() => setDismissed(rebuild)}
        >
          The library index is incomplete because Xaga didn’t finish building
          it. Rebuild it in Settings → General.
        </Alert>
      ) : (
        <Alert
          data-testid="index-rebuild-notice"
          role="status"
          notification
          severity="info"
        >
          <IndexRebuildProgress rebuild={rebuild} />
        </Alert>
      )}
    </Snackbar>
  );
}
