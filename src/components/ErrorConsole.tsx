import { feedText, visibleText } from "../text/displayText";
import { Typography } from "@mui/material";
import { Button } from "./controls/Button";
import { useEffect, useRef, useState } from "react";
import { usePlatform } from "../platform/Platform";
import type { ErrorConsoleSnapshot } from "../errorConsole";
import ArticleDiagnosticsDialog from "./dialogs/ArticleDiagnosticsDialog";
import FeedRefreshFailuresDialog from "./dialogs/FeedRefreshFailuresDialog";
import css from "./ErrorConsole.module.css";

export default function ErrorConsole() {
  const platform = usePlatform();
  const [snapshot, setSnapshot] = useState<ErrorConsoleSnapshot>({
    groups: [],
    revision: -1,
    selectedId: null,
  });
  const [status, setStatus] = useState("");
  const [details, setDetails] = useState<string | null>(null);
  const selected = useRef<HTMLLIElement | null>(null);
  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    const refresh = async () => {
      try {
        const next = await platform.readErrorConsole();
        if (active) {
          setSnapshot((previous) =>
            next.revision >= previous.revision ? next : previous
          );
          setStatus("");
        }
      } catch {
        if (active)
          setStatus(
            "Error history could not be read. Reopen the console to retry."
          );
      }
    };
    void platform
      .onErrorConsoleChanged(() => void refresh())
      .then(
        (unlisten) => {
          if (!active) unlisten();
          else {
            stop = unlisten;
            void refresh();
          }
        },
        () => {
          if (active)
            setStatus(
              "Error history updates are unavailable. Reopen the console to retry."
            );
        }
      );
    return () => {
      active = false;
      stop?.();
    };
  }, [platform]);
  useEffect(() => {
    selected.current?.scrollIntoView?.({ block: "nearest" });
    selected.current?.focus();
  }, [snapshot.selectedId]);
  const group = snapshot.groups.find((g) => g.id === details);
  return (
    <main className={css.Console}>
      <Typography variant="h5" component="h1">
        Error Console
      </Typography>
      <Typography>
        Errors from this session. History clears when Xaga quits.
      </Typography>
      <Typography role="status">{status}</Typography>
      {snapshot.revision >= 0 && snapshot.groups.length === 0 && (
        <Typography>No errors have been recorded.</Typography>
      )}
      <ul className={css.Groups}>
        {[...snapshot.groups].reverse().map((g) => (
          <li
            key={g.id}
            data-error-group={g.id}
            data-selected={g.id === snapshot.selectedId}
            aria-current={g.id === snapshot.selectedId ? "true" : undefined}
            tabIndex={-1}
            ref={g.id === snapshot.selectedId ? selected : undefined}
            className={css.Group}
          >
            <Typography component="h2" variant="subtitle1">
              {g.message}
            </Typography>
            <Typography>
              {(g.feedFailure && feedText(g.feedFailure.title)) ||
                (g.target && visibleText(g.target)) ||
                "Unknown target"}
            </Typography>
            <Typography variant="body2">
              {g.code} · {g.operation ?? "Unknown operation"} · {g.severity}
            </Typography>
            <Typography variant="body2">
              Occurrences: <span data-testid="error-count">{g.count}</span>
            </Typography>
            <Typography variant="body2">
              First:{" "}
              <time dateTime={new Date(g.firstAt).toISOString()}>
                {new Date(g.firstAt).toLocaleString()}
              </time>{" "}
              · Last:{" "}
              <time dateTime={new Date(g.lastAt).toISOString()}>
                {new Date(g.lastAt).toLocaleString()}
              </time>
            </Typography>
            {g.truncated && (
              <Typography>
                Some notification details exceeded the history limit.
              </Typography>
            )}
            {g.detail && (
              <Button
                data-testid="copy-error-diagnostics"
                onClick={() => {
                  void navigator.clipboard
                    .writeText(
                      JSON.stringify(
                        {
                          code: g.code,
                          operation: g.operation,
                          target: g.target,
                          detail: g.detail,
                        },
                        null,
                        2
                      )
                    )
                    .then(
                      () => setStatus("Diagnostics copied."),
                      () => setStatus("Clipboard access failed.")
                    );
                }}
              >
                Copy Diagnostics
              </Button>
            )}
            {(g.diagnosticId || g.feedFailure) && (
              <Button
                data-testid="retained-error-details"
                onClick={() => setDetails(g.id)}
              >
                Details
              </Button>
            )}
          </li>
        ))}
      </ul>
      {group?.diagnosticId && (
        <ArticleDiagnosticsDialog
          key={group.diagnosticId}
          open
          diagnosticId={group.diagnosticId}
          onClose={() => setDetails(null)}
        />
      )}
      {group?.feedFailure && (
        <FeedRefreshFailuresDialog
          failures={[group.feedFailure]}
          onClose={() => setDetails(null)}
        />
      )}
    </main>
  );
}
