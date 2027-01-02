import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  useMediaQuery,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { LockIcon } from "../icons/LockIcon";
import {
  usePlatform,
  type CopiedLibrary,
  type LibraryStatus,
  type LibraryUpgrade,
} from "../../platform/Platform";
import { subscribe } from "../../hooks/useEvents";
import { errorMessage } from "../../platform/errors";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { isIos } from "../../utils/isIos";
import css from "./Sidebar.module.css";

const releasesUrl = "https://github.com/reedable/xaga/releases";

// Each folder is listed, so that the user can see why one cannot be opened.
const contentsLabel: Record<CopiedLibrary["contents"], string> = {
  library: "",
  unsupported_library: " (can’t be opened by this version of Xaga)",
  empty: " (empty, opens as a new library)",
  other: " (not a Xaga library)",
};

const canOpen = ({ contents }: CopiedLibrary) =>
  contents === "library" || contents === "empty";

function explanation(status: LibraryStatus): string {
  if (status.openBlocked) {
    if (status.storedVersion) {
      return `Xaga cannot open this library. Its version or directory layout is unsupported (library version ${status.storedVersion}).`;
    }
    return status.metadataError
      ? `Xaga cannot determine this library’s version. ${status.metadataError}`
      : "Xaga cannot open this library because its version is unknown.";
  }
  switch (status.readOnlyCause) {
    case "older":
      return `Library version ${status.storedVersion} needs an upgrade for Xaga ${status.appVersion}.${isIos ? " Upgrade it with Xaga on a Mac, then copy it here." : ""}`;
    case "newer":
      return `Library version ${status.storedVersion} requires a compatible Xaga release. This Xaga uses ${status.appVersion}.`;
    case "pending_upgrade":
      return `A previous upgrade was interrupted. Xaga can resume it and upgrade this library to ${status.appVersion}.`;
    case "pending_other_version":
      return `A newer Xaga version started upgrading this library to ${status.pendingTarget}. Update Xaga to finish the upgrade.`;
    case "lock_unavailable":
      return "This Xaga instance has no library write lock. Close other processes using this library, then return to this window. If it stays read-only, reopen the library. No upgrade is required.";
    default:
      return "Reopen this library to establish compatibility and write access.";
  }
}

export default function LibraryUpgradeControl({
  badgeContainer,
}: {
  badgeContainer: HTMLSpanElement | null;
}) {
  const platform = usePlatform();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const [status, setStatus] = useState<LibraryStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [upgrade, setUpgrade] = useState<LibraryUpgrade>({ state: "idle" });
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const [libraries, setLibraries] = useState<CopiedLibrary[]>([]);
  const [switching, setSwitching] = useState(false);
  const submitGuard = useRef(false);
  const mounted = useRef(true);
  const continued = useRef(false);
  useEffect(() => {
    mounted.current = true;
    platform
      .getLibraryStatus()
      .then((value) => {
        if (mounted.current) {
          setStatus(value);
          if (value.readOnlyCause && !continued.current) setOpen(true);
        }
      })
      .catch(() => {
        if (mounted.current) {
          setOpen(true);
          setError(
            "Library status could not be read. Close and reopen Xaga to check the library."
          );
        }
      });
    platform
      .getLibraryUpgrade()
      .then((value) => {
        if (mounted.current && !continued.current && value.state !== "idle") {
          setUpgrade(value);
          setOpen(true);
        }
      })
      .catch(() => {});
    return () => {
      mounted.current = false;
    };
  }, [platform]);

  // Copying or removing a library in Finder or Files changes the list.
  useEffect(() => {
    if (!open || !isIos) return;
    let cancelled = false;
    platform
      .listCopiedLibraries()
      .then((value) => {
        if (!cancelled) setLibraries(value);
      })
      .catch(() => {
        if (!cancelled)
          setError("The libraries on this device could not be listed.");
      });
    return () => {
      cancelled = true;
    };
  }, [open, platform]);

  useEffect(
    () => subscribe(() => platform.onLibrarySwitching(setSwitching)),
    [platform]
  );

  const openLibrary = async (name: string) => {
    setSwitching(true);
    setError(null);
    try {
      // A new page replaces this one when the library opens.
      await platform.setLibrary(name);
    } catch (reason) {
      if (!mounted.current) return;
      setSwitching(false);
      setError(errorMessage(reason));
    }
  };

  useEffect(() => {
    let latest = 0;
    return subscribe(() =>
      platform.onLibraryModeChanged((readOnly) => {
        const request = ++latest;
        if (!readOnly) setOpen(false);
        platform
          .getLibraryStatus()
          .then((value) => {
            if (mounted.current && request === latest) {
              setStatus(value);
              setError(null);
            }
          })
          .catch(() => {});
      })
    );
  }, [platform]);

  const restart = useCallback(async () => {
    setRestarting(true);
    try {
      const message = await platform.restartAfterLibraryUpgrade();
      if (mounted.current) setError(message);
    } catch {
      if (mounted.current)
        setError(
          "The library upgrade completed, but Xaga could not restart. Close Xaga and reopen this library."
        );
    } finally {
      if (mounted.current) setRestarting(false);
    }
  }, [platform]);

  useEffect(() => {
    if (upgrade.state !== "running") return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const next = await platform.getLibraryUpgrade();
        if (cancelled) return;
        setUpgrade(next);
        setError(null);
        if (next.state === "running") timer = setTimeout(poll, 500);
      } catch {
        if (!cancelled) {
          setError(
            "Progress could not be read. The upgrade may still be running; keep Xaga open while it checks again."
          );
          timer = setTimeout(poll, 1000);
        }
      }
    };
    timer = setTimeout(poll, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [platform, upgrade.state]);

  // Restarting hides the report, so wait for the user when it lists files.
  const skipped = upgrade.state === "succeeded" ? upgrade.report.skipped : [];
  const restartsItself = upgrade.state === "succeeded" && !skipped.length;
  useEffect(() => {
    if (restartsItself) void restart();
  }, [restartsItself, restart]);

  const start = async (backup: boolean) => {
    if (!status || submitGuard.current) return;
    submitGuard.current = true;
    setSubmitting(true);
    setError(null);
    try {
      setUpgrade(await platform.startLibraryUpgrade(status.path, backup));
    } catch {
      // A lost IPC response does not prove the conversion failed to start.
      setUpgrade({ state: "running", progress: null });
      setError(
        "The upgrade response was interrupted. Checking its current progress…"
      );
    } finally {
      submitGuard.current = false;
      if (mounted.current) setSubmitting(false);
    }
  };
  const cause = status?.readOnlyCause;
  const mandatory = status?.openBlocked ?? true;
  const canUpgrade =
    !isIos && !mandatory && (cause === "older" || cause === "pending_upgrade");
  const needsNewApp =
    !mandatory && (cause === "newer" || cause === "pending_other_version");
  const busy =
    submitting || upgrade.state === "running" || restarting || switching;
  const description = status
    ? explanation(status)
    : (error ?? "Checking library compatibility…");
  const close = async () => {
    if (busy || mandatory) return;
    if (!readOnly) {
      setOpen(false);
      setError(null);
      return;
    }
    try {
      await platform.continueLibraryReadOnly();
      continued.current = true;
      setOpen(false);
      setError(null);
    } catch {
      setError(
        "Read-only startup could not continue. Try again or reopen Xaga."
      );
    }
  };
  const progress = upgrade.state === "running" ? upgrade.progress : null;
  const succeeded = upgrade.state === "succeeded";
  return (
    <>
      {badgeContainer &&
        createPortal(
          <Button
            data-testid="library-options-trigger"
            iconOnly={!isIos}
            capsule={isIos}
            size="small"
            variant={readOnly ? "destructive" : "normal"}
            className={css.ReadOnlyLock}
            data-read-only-cause={cause}
            aria-haspopup="dialog"
            aria-label={
              readOnly ? "Read-only library options" : "Library options"
            }
            title={readOnly ? "This library is read-only" : undefined}
            onClick={() => {
              setOpen(true);
              setStatus(null);
              platform
                .getLibraryStatus()
                .then(setStatus)
                .catch(() => {
                  setError(
                    "Library status could not be read. Close and reopen Xaga to check the library."
                  );
                });
              platform
                .getLibraryUpgrade()
                .then(setUpgrade)
                .catch(() => {});
            }}
          >
            {readOnly && <LockIcon className={css.ReadOnlyLockIcon} />}
            {isIos && (readOnly ? "Read-Only" : "Library")}
          </Button>,
          badgeContainer
        )}
      <AlertDialog
        detailed
        // An open dialog hides the status of the switch from screen readers.
        open={open && !switching}
        transitionDuration={animate ? undefined : 0}
        slotProps={{
          backdrop: { transitionDuration: animate ? undefined : 0 },
          paper: {
            ...{
              "data-upgrade-state": upgrade.state,
              "data-library-version": status?.storedVersion ?? "unversioned",
              "data-target-version": status?.appVersion,
              "data-read-only-cause": cause,
            },
          },
        }}
        onClose={() => void close()}
        aria-labelledby="library-upgrade-title"
        aria-describedby="library-upgrade-description"
      >
        <DialogTitle id="library-upgrade-title">
          {succeeded
            ? "Library Upgrade Complete"
            : upgrade.state === "running"
              ? "Upgrading Library"
              : needsNewApp
                ? "Upgrade Xaga"
                : canUpgrade && status
                  ? `Upgrade Library ${status.storedVersion ? `from ${status.storedVersion} ` : ""}to ${status.appVersion}`
                  : mandatory && status
                    ? "Library cannot open."
                    : readOnly
                      ? "Read-Only Library"
                      : "Library"}
        </DialogTitle>
        <DialogContent>
          <div
            id="library-upgrade-description"
            className={css.UpgradeDescription}
          >
            {succeeded ? (
              <DialogContentText role="status">
                {restarting
                  ? "Restarting Xaga to reopen this library…"
                  : "Conversion is complete. Restart Xaga to reopen this library."}
              </DialogContentText>
            ) : upgrade.state === "running" ? (
              <div role="status">
                {progress?.phase === "backing_up"
                  ? "Backing up the library…"
                  : progress?.phase === "finishing"
                    ? "Finishing conversion and cache reconciliation…"
                    : progress?.phase === "converting"
                      ? "Converting library and reconciling cache…"
                      : "Preparing library upgrade…"}
                {progress && progress.phase !== "backing_up" && (
                  <p>
                    {progress.converted} files converted · {progress.unchanged}{" "}
                    unchanged · {progress.reconciled} cache entries reconciled
                  </p>
                )}
                <p>Keep Xaga open until the upgrade finishes.</p>
              </div>
            ) : (
              <>
                {(cause !== "older" || !canUpgrade) && (
                  <DialogContentText>
                    {readOnly || !status
                      ? description
                      : "You can read and change this library."}
                  </DialogContentText>
                )}
                {canUpgrade && (
                  <>
                    <DialogContentText>
                      Older versions of Xaga will not be able to edit this
                      library after the upgrade.
                    </DialogContentText>
                    <DialogContentText>
                      Close other Xaga windows before upgrading. Backup and
                      Upgrade saves an archive in a folder you choose. Index
                      files are excluded and can be rebuilt. If you choose
                      Upgrade, back up the library folder yourself first. To
                      undo an upgrade, restore a backup of the library.
                    </DialogContentText>
                  </>
                )}
                {upgrade.state === "failed" && (
                  <Alert severity="error" className={css.UpgradeParagraph}>
                    {upgrade.message}
                    {upgrade.errors.length > 0 && (
                      <details>
                        <summary>Upgrade problems</summary>
                        <ul>
                          {upgrade.errors.map((message, i) => (
                            <li key={i}>{message}</li>
                          ))}
                        </ul>
                      </details>
                    )}
                  </Alert>
                )}
              </>
            )}
          </div>
          {skipped.length > 0 && (
            <Alert
              severity="warning"
              className={css.UpgradeParagraph}
              data-testid="upgrade-skipped"
            >
              These files were not converted, because an article or annotation
              in them has a <code>comment</code> property beside{" "}
              <code>note</code>, or one that is not text. Xaga now reads only{" "}
              <code>comment</code>. Edit these files in another editor to keep
              the comment you want.
              <ul>
                {skipped.map((file) => (
                  <li key={file}>{file}</li>
                ))}
              </ul>
            </Alert>
          )}
          {(upgrade.state === "failed" || upgrade.state === "succeeded") &&
            upgrade.readError && (
              <Alert severity="warning" className={css.UpgradeParagraph}>
                {upgrade.readError}
              </Alert>
            )}
          {libraries.length > 0 && upgrade.state !== "running" && (
            <section
              aria-labelledby="copied-libraries-title"
              className={css.UpgradeParagraph}
            >
              <h3
                id="copied-libraries-title"
                className={css.CopiedLibrariesTitle}
              >
                Libraries on This Device
              </h3>
              <ul className={css.CopiedLibraries}>
                {libraries.map((library) => (
                  <li key={library.name}>
                    <span>
                      {library.name}
                      {library.isOpen
                        ? " (open)"
                        : contentsLabel[library.contents]}
                    </span>
                    {!library.isOpen && canOpen(library) && (
                      <Button
                        aria-label={`Open ${library.name}`}
                        disabled={busy}
                        onClick={() => void openLibrary(library.name)}
                      >
                        Open
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
            </section>
          )}
          {error && (
            <Alert severity="error" className={css.UpgradeParagraph}>
              {error}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          {!busy && mandatory && (
            <Button
              variant={
                needsNewApp || succeeded || canUpgrade ? "normal" : "primary"
              }
              data-testid="quit-xaga"
              onClick={() => void platform.quitApp()}
            >
              Quit
            </Button>
          )}
          {!busy && !mandatory && (
            <Button
              variant={
                needsNewApp || succeeded || canUpgrade ? "normal" : "primary"
              }
              data-testid="continue-read-only"
              onClick={() => void close()}
            >
              {readOnly ? "Continue Read-Only" : "Done"}
            </Button>
          )}
          {needsNewApp ? (
            <Button
              variant="primary"
              data-testid="upgrade-xaga"
              onClick={() => {
                setError(null);
                platform
                  .openUrl(releasesUrl)
                  .catch(() =>
                    setError(
                      "The releases page could not be opened. Try Upgrade Xaga again."
                    )
                  );
              }}
            >
              Upgrade Xaga
            </Button>
          ) : succeeded ? (
            <Button
              variant="primary"
              data-testid="restart-xaga"
              disabled={busy}
              onClick={() => void restart()}
            >
              Restart Xaga
            </Button>
          ) : canUpgrade ? (
            <Button
              data-testid={
                upgrade.state === "failed"
                  ? "retry-library-upgrade"
                  : "upgrade-library"
              }
              disabled={busy}
              onClick={() => void start(false)}
            >
              {upgrade.state === "failed" ? "Retry Library Upgrade" : "Upgrade"}
            </Button>
          ) : null}
          {canUpgrade && !succeeded && (
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => void start(true)}
            >
              Backup and Upgrade
            </Button>
          )}
        </DialogActions>
      </AlertDialog>
    </>
  );
}
