import {
  DialogActions,
  DialogContent,
  DialogTitle,
  Typography,
} from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { useCallback, useEffect, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import type { ArticleDiagnostic } from "../../types";

type ArticleDiagnosticsDialogProps = {
  open: boolean;
  diagnosticId: string;
  onClose: () => void;
};

export default function ArticleDiagnosticsDialog({
  open,
  diagnosticId,
  onClose,
}: ArticleDiagnosticsDialogProps) {
  const platform = usePlatform();
  const [diagnostic, setDiagnostic] = useState<ArticleDiagnostic | null>(null);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!open) return;
    let active = true;

    platform.getArticleDiagnostic(diagnosticId).then(
      (result) => {
        if (active) setDiagnostic(result);
      },
      () => {
        if (active) setStatus("Diagnostics could not be read.");
      }
    );

    return () => {
      active = false;
    };
  }, [diagnosticId, open, platform]);

  const handleCopy = useCallback(async () => {
    if (!diagnostic) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(diagnostic, null, 2));
      setStatus("Diagnostics copied.");
    } catch {
      setStatus(
        "Clipboard access failed. Diagnostics are also in the Xaga log."
      );
    }
  }, [diagnostic]);

  return (
    <Sheet kind="report" open={open} onClose={onClose}>
      <DialogTitle>Loading Diagnostics</DialogTitle>
      <DialogContent>
        <Typography variant="inherit">
          {diagnostic
            ? `Attempt ${diagnostic.id}`
            : "No recent diagnostic record available."}
        </Typography>
        {diagnostic?.events
          .filter(
            (event) => event.outcome === "failed" || event.outcome === "warning"
          )
          .map((event, index) => (
            <Typography key={index} variant="inherit" sx={{ mt: 1 }}>
              {event.step.replaceAll("_", " ")}: {event.code || event.outcome} (
              {event.elapsedMs} ms)
            </Typography>
          ))}
        <Typography variant="inherit" sx={{ mt: 2 }}>
          {diagnostic?.events.some((event) => event.download) &&
            "Download diagnostics include URLs, query parameters, and local paths. Review before sharing."}
        </Typography>
        <Typography role="status" variant="inherit" sx={{ mt: 2 }}>
          {status}
        </Typography>
      </DialogContent>
      <DialogActions>
        <Button
          data-testid="copy-diagnostics"
          disabled={!diagnostic}
          onClick={handleCopy}
        >
          Copy Diagnostics
        </Button>
        <Button data-testid="close" onClick={onClose}>
          Close
        </Button>
      </DialogActions>
    </Sheet>
  );
}
