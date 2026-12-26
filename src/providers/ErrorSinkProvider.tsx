import { Snackbar, ThemeProvider } from "@mui/material";
import { Alert } from "../components/controls/Alert";
import { Button } from "../components/controls/Button";
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createAppTheme } from "../theme/appTheme";
import { PlatformContext } from "../platform/Platform";
import { FeedRefreshError } from "../utils/feedRefreshError";
import type { FeedRefreshFailure } from "../types";
import FeedRefreshFailuresDialog from "../components/dialogs/FeedRefreshFailuresDialog";
import ArticleDiagnosticsDialog from "../components/dialogs/ArticleDiagnosticsDialog";
import { errorMessage, isAppError } from "../platform/errors";
import { isAbortError } from "../types";
import ArticleLoadError from "../utils/ArticleLoadError";
import FaviconLoadError from "../utils/FaviconLoadError";
import css from "./ErrorSinkProvider.module.css";
import ErrorSinkContext, {
  type ErrorSinkContextType,
} from "./ErrorSinkContext";

/** The app theme for what is shown here. AppearanceProvider supplies it to the
 *  rest of the app, but reports its own errors through this provider, so it is
 *  inside it. */
function AppTheme({ children }: { children: ReactNode }) {
  const [theme] = useState(() =>
    createAppTheme(
      document.documentElement.dataset.theme === "dark" ? "dark" : "light"
    )
  );
  return <ThemeProvider theme={theme}>{children}</ThemeProvider>;
}

/**
 * Shows user-facing error: one MUI Snackbar, queued in arrival order.
 * Displays the user-safe `message`; `detail` goes to the console.
 *
 * Errors arrive through:
 *  - The platform error subscription.
 *  - `pushError(e)` calls.
 *  - Unhandled promise rejections that carry an `AppError`.
 */
export default function ErrorSinkProvider({
  children,
  subscribeErrors,
}: {
  children: ReactNode;
  subscribeErrors?: (callback: (error: unknown) => void) => Promise<() => void>;
}) {
  const platform = useContext(PlatformContext);
  const [notifications, setNotifications] = useState<
    {
      id: number;
      message: string;
      severity: "error" | "warning";
      diagnosticId: string | null;
      feedFailures?: readonly FeedRefreshFailure[];
      persistent: boolean;
      cause?: string;
      groupId: Promise<string | null>;
    }[]
  >([]);
  const [detailsId, setDetailsId] = useState<string | null>(null);
  const [feedDetailsOpen, setFeedDetailsOpen] = useState(false);
  const nextId = useRef(0);
  const current = notifications[0];
  const diagnosticId = current?.diagnosticId;
  const message = current?.message;
  const severity = current?.severity;
  const dismiss = () => {
    if (detailsId || feedDetailsOpen) return;
    setNotifications((queue) =>
      queue.filter((item) => item.id !== current?.id)
    );
  };
  const reportedIcons = useRef(new Set<string>());

  const pushError = useCallback(
    (e: unknown, cause?: string) => {
      // Aborts (navigation/unmount cancelling an in-flight request) are not
      // failures — never surface them. Every catch can forward safely.
      if (isAbortError(e)) return;
      const favicon = e instanceof FaviconLoadError;
      if (favicon) {
        if (reportedIcons.current.has(e.articleUrl)) return;
        reportedIcons.current.add(e.articleUrl);
      }
      const diagnosticId =
        e instanceof ArticleLoadError || favicon
          ? e.diagnosticId || null
          : isAppError(e)
            ? (e.diagnosticId ?? null)
            : null;
      if (!favicon && !(e instanceof ArticleLoadError)) {
        if (isAppError(e)) console.error(`[${e.code}] ${e.detail}`);
        else console.error(e);
      }
      const message =
        e instanceof ArticleLoadError
          ? `Article loading failed during ${e.step.replaceAll("_", " ")}. ${e.message}`
          : favicon
            ? e.message
            : errorMessage(e);
      const metadata =
        e && typeof e === "object"
          ? (e as { operation?: string; target?: string })
          : {};
      const base = {
        code:
          e instanceof ArticleLoadError
            ? isAppError(e.cause)
              ? e.cause.code
              : "article:load"
            : favicon
              ? "favicon:load"
              : isAppError(e)
                ? e.code
                : e instanceof Error
                  ? e.name
                  : "unknown",
        operation:
          e instanceof ArticleLoadError
            ? (e.operation ?? null)
            : favicon
              ? "favicon"
              : (metadata.operation ?? null),
        target: favicon ? e.articleUrl : (metadata.target ?? null),
        message,
        severity: favicon ? ("warning" as const) : ("error" as const),
        diagnosticId,
        detail: isAppError(e)
          ? e.detail
          : e instanceof ArticleLoadError && isAppError(e.cause)
            ? e.cause.detail
            : "",
        feedFailure: null,
      };
      const retain = (
        notification: import("../errorConsole").ErrorNotification
      ) =>
        platform?.retainErrorNotification?.(notification).catch((error) => {
          console.error("Error history unavailable", error);
          return null;
        }) ?? Promise.resolve(null);
      const groupId =
        e instanceof FeedRefreshError && e.failures.length
          ? Promise.all(
              e.failures.map((failure) =>
                retain({
                  ...base,
                  code: failure.code,
                  operation: "refresh",
                  target: failure.id,
                  message: failure.message,
                  feedFailure: failure,
                })
              )
            ).then((ids) => (ids.length === 1 ? ids[0] : null))
          : retain(base);
      const notification = {
        id: nextId.current++,
        groupId,
        message,
        diagnosticId,
        feedFailures: e instanceof FeedRefreshError ? e.failures : undefined,
        persistent: !!diagnosticId || e instanceof FeedRefreshError,
        cause,
        severity: favicon ? ("warning" as const) : ("error" as const),
      };
      setNotifications((queue) =>
        cause && queue.some((item) => item.cause === cause)
          ? queue
          : [...queue, notification]
      );
    },
    [platform]
  );

  useEffect(() => {
    if (!subscribeErrors) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    subscribeErrors((error) => {
      if (!disposed) pushError(error);
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch((error) => {
        if (!disposed) pushError(error);
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [subscribeErrors, pushError]);

  // Catch-all for rejected `invoke` promises no caller handled. Only surface
  // recognized AppErrors; leave other rejections to their own handlers.
  useEffect(() => {
    const onRejection = (event: PromiseRejectionEvent) => {
      if (isAppError(event.reason)) pushError(event.reason);
    };
    window.addEventListener("unhandledrejection", onRejection);
    return () => window.removeEventListener("unhandledrejection", onRejection);
  }, [pushError]);

  const value = useMemo<ErrorSinkContextType>(
    () => ({ pushError }),
    [pushError]
  );

  return (
    <ErrorSinkContext.Provider value={value}>
      {children}
      <AppTheme key={current?.id ?? "empty"}>
        <Snackbar
          className={css.Notification}
          data-details-open={detailsId || feedDetailsOpen ? "" : undefined}
          open={!!current}
          autoHideDuration={current?.persistent ? null : 6000}
          onClose={(_, reason) => {
            if (reason !== "clickaway") dismiss();
          }}
          anchorOrigin={{ vertical: "bottom", horizontal: "center" }}
        >
          <Alert notification severity={severity} onClose={dismiss}>
            {message}
            <div className={css.Actions}>
              <Button
                data-testid="open-error-console"
                size="small"
                onClick={() => {
                  if (current && platform)
                    void current.groupId
                      .then((id) => platform.openErrorConsole(id))
                      .catch((error) =>
                        console.error("Error console unavailable", error)
                      );
                }}
              >
                Open Error Console
              </Button>
              {!!current?.feedFailures?.length && (
                <Button
                  data-testid="feed-refresh-details"
                  size="small"
                  onClick={() => setFeedDetailsOpen(true)}
                >
                  Details
                </Button>
              )}
              {diagnosticId && (
                <Button
                  data-testid="diagnostic-details"
                  size="small"
                  onClick={() => setDetailsId(diagnosticId)}
                >
                  Details
                </Button>
              )}
            </div>
          </Alert>
        </Snackbar>
      </AppTheme>
      {feedDetailsOpen && current?.feedFailures && (
        <AppTheme>
          <FeedRefreshFailuresDialog
            failures={current.feedFailures}
            onClose={() => setFeedDetailsOpen(false)}
          />
        </AppTheme>
      )}
      {detailsId && (
        <AppTheme>
          <ArticleDiagnosticsDialog
            key={detailsId}
            open
            diagnosticId={detailsId}
            onClose={() => setDetailsId(null)}
          />
        </AppTheme>
      )}
    </ErrorSinkContext.Provider>
  );
}
