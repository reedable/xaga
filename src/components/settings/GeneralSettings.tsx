import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { SettingsControlLabel } from "./SettingsControlLabel";
import {
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  Checkbox,
  Switch,
  FormControlLabel,
  TextField,
  Typography,
} from "@mui/material";
import { Button } from "../controls/Button";
import { useEffect, useId, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { NumericSetting } from "./NumericSetting";
import { FetchNumber } from "./FetchSettingControls";
import { useSettings } from "../../hooks/useSettings";
import css from "./GeneralSettings.module.css";

export function GeneralSettings() {
  const pdfHelpId = useId();
  const refreshHelpId = useId();
  const {
    library,
    switchLibrary,
    refreshOnStartup,
    setRefreshOnStartup,
    inlinePdfReader,
    setInlinePdfReader,
  } = useSettings();

  return (
    <div className={css.General}>
      <Typography component="h1" variant="h6" gutterBottom>
        General
      </Typography>

      <div className={css.LibrarySection}>
        <Typography variant="subtitle2" gutterBottom>
          Library location
        </Typography>

        <div className={css.LibraryRow}>
          <TextField
            value={library}
            size="small"
            slotProps={{ input: { readOnly: true } }}
            fullWidth
          />

          <Button
            data-testid="switch-library"
            variant="outlined"
            onClick={switchLibrary}
            className={css.SwitchButton}
          >
            Switch library
          </Button>
        </div>
      </div>

      <DocumentIndexingSetting />
      <ReadingHistorySetting />

      <Typography
        component="h2"
        variant="subtitle1"
        className={css.SectionHeading}
      >
        Size limits
      </Typography>
      <Typography
        variant="body2"
        color="text.secondary"
        className={css.SectionDescription}
      >
        Larger inputs can use more memory. Changes apply to the next import or
        feed request.
      </Typography>
      <ImportSizeSetting />
      <FetchNumber
        setting="feedMaxBodyBytes"
        label="Maximum feed response size"
        unit="MiB"
        description="Feed downloads; 10 MiB by default. Counts decompressed bytes."
      />
      <Typography
        component="h2"
        variant="subtitle1"
        className={css.SectionHeading}
      >
        Timeouts
      </Typography>
      <Typography
        variant="body2"
        color="text.secondary"
        className={css.SectionDescription}
      >
        Longer waits allow slow websites more time but delay failures. Changes
        apply to new article loads and feed requests.
      </Typography>
      <FetchNumber
        setting="loaderTimeoutSecs"
        label="Article load timeout"
        unit="sec"
        description="Article loading and image recovery. Default: 10 seconds."
      />
      <FetchNumber
        setting="feedTimeoutSecs"
        label="Feed request timeout"
        unit="sec"
        description="Connection, response, and body reading. Default: 10 seconds."
      />

      <ModelDownloadPromptSetting />

      <div className={css.RefreshSection}>
        <FormControlLabel
          data-testid="inline-pdf-reader"
          control={
            <Checkbox
              slotProps={{
                input: {
                  name: "inline-pdf-reader",
                  "aria-labelledby": `${pdfHelpId}-label`,
                  "aria-describedby": pdfHelpId,
                },
              }}
              checked={inlinePdfReader}
              onChange={(e) => setInlinePdfReader(e.target.checked)}
            />
          }
          disableTypography
          sx={{ alignItems: "flex-start" }}
          label={
            <SettingsControlLabel
              id={pdfHelpId}
              label="Show PDFs in the reading pane"
            >
              When off, PDFs open in your default app.
            </SettingsControlLabel>
          }
        />
      </div>

      <div className={css.RefreshSection}>
        <FormControlLabel
          data-testid="refresh-on-startup"
          control={
            <Checkbox
              slotProps={{
                input: {
                  name: "refresh-on-startup",
                  "aria-labelledby": `${refreshHelpId}-label`,
                  "aria-describedby": refreshHelpId,
                },
              }}
              checked={refreshOnStartup}
              onChange={(e) => setRefreshOnStartup(e.target.checked)}
            />
          }
          disableTypography
          sx={{ alignItems: "flex-start" }}
          label={
            <SettingsControlLabel
              id={refreshHelpId}
              label="Refresh all feeds on start-up"
            >
              Contacts subscribed websites automatically on the next startup.
            </SettingsControlLabel>
          }
        />
      </div>
    </div>
  );
}

const MIB = 1024 * 1024;

function ImportSizeSetting() {
  const platform = usePlatform();
  const { saveSettings, refreshVersion } = useSettings();
  const { pushError } = useErrorSink();
  const [savedBytes, setSavedBytes] = useState<number | null>(null);
  useEffect(() => {
    let active = true;
    platform
      .getImportMaxBytes()
      .then((limit) => {
        if (active) setSavedBytes(limit);
      })
      .catch((error) => {
        if (active) pushError(error);
      });
    return () => {
      active = false;
    };
  }, [platform, pushError, refreshVersion]);
  return (
    <NumericSetting
      name="importMaxBytes"
      label="Maximum import file size"
      savedValue={savedBytes === null ? null : String(savedBytes / MIB)}
      minimum={1n}
      maximum={BigInt(Math.floor(Number.MAX_SAFE_INTEGER / MIB))}
      unit="MiB"
      description="Feed and bookmark import files."
      saveValue={async (value) => {
        const bytes = Number(value) * MIB;
        const saved = await saveSettings(() =>
          platform.setImportMaxBytes(bytes)
        );
        if (saved) setSavedBytes(bytes);
        return saved;
      }}
    />
  );
}

function ModelDownloadPromptSetting() {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [enabled, setEnabled] = useState<boolean>();
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void platform
      .getModelDownloadPrompt()
      .then((value) => {
        if (!cancelled) setEnabled(value);
      })
      .catch((error) => {
        if (!cancelled) pushError(error);
      });
    return () => {
      cancelled = true;
    };
  }, [platform, pushError]);

  async function update(value: boolean) {
    setSaving(true);
    try {
      await platform.setModelDownloadPrompt(value);
      setEnabled(value);
    } catch (error) {
      pushError(error);
    } finally {
      setSaving(false);
    }
  }

  return (
    <FormControlLabel
      label="Ask to download the search model at launch"
      control={
        <Switch
          checked={enabled ?? false}
          disabled={enabled === undefined || saving}
          onChange={(event) => void update(event.target.checked)}
          slotProps={{
            input: { name: "model-download-prompt", role: "switch" },
          }}
        />
      }
    />
  );
}

function DocumentIndexingSetting() {
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const startup = useEmbeddingStartupState();
  const { pushError } = useErrorSink();
  const [pending, setPending] = useState(false);
  const helpId = useId();

  async function save(enabled: boolean) {
    setPending(true);
    try {
      await platform.setDocumentIndexing(enabled);
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <FormControlLabel
        label="Index documents"
        control={
          <Switch
            checked={startup !== "disabled"}
            disabled={readOnly || pending || startup === "loading"}
            onChange={(_, checked) => void save(checked)}
            slotProps={{
              input: { name: "document-indexing", "aria-describedby": helpId },
            }}
          />
        }
      />
      <Typography id={helpId} variant="body2" color="text.secondary">
        Indexing uses computation and makes browsing faster. With indexing off,
        Xaga reads saved files, which can take longer. Text Search, Topics,
        Sites, Tags, Favorites, and the Inspector are unavailable.
      </Typography>
    </>
  );
}

function ReadingHistorySetting() {
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const [enabled, setEnabled] = useState<boolean>();
  const [hasHistory, setHasHistory] = useState<boolean>();
  const [pending, setPending] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const helpId = useId();

  useEffect(() => {
    let active = true;
    Promise.all([
      platform.getReadingHistoryEnabled(),
      platform.hasSavedReadingHistory(),
    ]).then(
      ([value, saved]) => {
        if (active) {
          setEnabled(value);
          setHasHistory(saved);
        }
      },
      (error) => {
        if (active) pushError(error);
      }
    );
    return () => {
      active = false;
    };
  }, [platform, pushError]);

  async function save(value: boolean) {
    setPending(true);
    try {
      await platform.setReadingHistoryEnabled(value);
      setEnabled(value);
      if (!value) setHasHistory(await platform.hasSavedReadingHistory());
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
    }
  }

  async function clear() {
    setPending(true);
    try {
      await platform.clearReadingHistory();
      setHasHistory(false);
      setConfirmClear(false);
    } catch (error) {
      pushError(error);
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <FormControlLabel
        label="Record reading history"
        control={
          <Switch
            checked={enabled ?? false}
            disabled={readOnly || pending || enabled === undefined}
            onChange={(_, checked) => void save(checked)}
            slotProps={{
              input: { name: "reading-history", "aria-describedby": helpId },
            }}
          />
        }
      />
      <Typography id={helpId} variant="body2" color="text.secondary">
        {readOnly
          ? "Open this library with write access to change its reading history settings."
          : "Save reading history in this library. Turning this off pauses recording and keeps saved history."}
      </Typography>
      <Button
        color="error"
        data-testid="clear-reading-history"
        disabled={
          readOnly ||
          pending ||
          enabled === undefined ||
          (!enabled && hasHistory !== true)
        }
        onClick={() => setConfirmClear(true)}
      >
        Clear History
      </Button>
      {enabled === false && hasHistory === false && (
        <Typography variant="body2" color="text.secondary">
          No reading history is saved in this library.
        </Typography>
      )}
      <Dialog
        open={confirmClear}
        onClose={() => !pending && setConfirmClear(false)}
      >
        <DialogTitle>Clear History</DialogTitle>
        <DialogContent>
          <DialogContentText>
            Remove this library’s saved reading visits and Back/Forward history.
          </DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button disabled={pending} onClick={() => setConfirmClear(false)}>
            Cancel
          </Button>
          <Button
            color="error"
            disabled={pending || readOnly}
            data-testid="confirm-clear-reading-history"
            onClick={() => void clear()}
          >
            Clear History
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
