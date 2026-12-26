import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
} from "@mui/material";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { useEffect, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { IndexRebuildSetting } from "./IndexRebuildSetting";
import { NumericSetting } from "./NumericSetting";
import { FetchNumber } from "./FetchSettingControls";
import { useSettings } from "../../hooks/useSettings";
import {
  SettingsGroup,
  SettingsRow,
  SettingsSwitch,
} from "../controls/SettingsGroup";

export function GeneralSettings() {
  const {
    library,
    switchLibrary,
    refreshOnStartup,
    setRefreshOnStartup,
    inlinePdfReader,
    setInlinePdfReader,
  } = useSettings();

  return (
    <div>
      <SettingsGroup>
        <SettingsRow label="Library location" description={library}>
          <Button data-testid="switch-library" onClick={switchLibrary}>
            Switch Library
          </Button>
        </SettingsRow>
        <SettingsSwitch
          name="refresh-on-startup"
          label="Refresh all feeds on start-up"
          description="Contacts subscribed websites automatically on the next startup."
          checked={refreshOnStartup}
          onChange={setRefreshOnStartup}
        />
        <SettingsSwitch
          name="inline-pdf-reader"
          label="Show PDFs in the reading pane"
          description="When off, PDFs open in your default app."
          checked={inlinePdfReader}
          onChange={setInlinePdfReader}
        />
      </SettingsGroup>

      <SettingsGroup>
        <DocumentIndexingSetting />
        <IndexRebuildSetting />
        <ModelDownloadPromptSetting />
      </SettingsGroup>

      <SettingsGroup>
        <ReadingHistorySetting />
      </SettingsGroup>

      <SettingsGroup
        title="Size limits"
        description="Larger inputs can use more memory. Changes apply to the next import or feed request."
      >
        <ImportSizeSetting />
        <FetchNumber
          setting="feedMaxBodyBytes"
          label="Maximum feed response size"
          unit="MiB"
          description="Feed downloads; 10 MiB by default. Counts decompressed bytes."
        />
      </SettingsGroup>

      <SettingsGroup
        title="Timeouts"
        description="Longer waits allow slow websites more time but delay failures. Changes apply to new article loads and feed requests."
      >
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
      </SettingsGroup>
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
    <SettingsSwitch
      name="model-download-prompt"
      label="Ask to download the search model at launch"
      checked={enabled ?? false}
      disabled={enabled === undefined || saving}
      onChange={(value) => void update(value)}
    />
  );
}

function DocumentIndexingSetting() {
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const startup = useEmbeddingStartupState();
  const { pushError } = useErrorSink();
  const [pending, setPending] = useState(false);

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
    <SettingsSwitch
      name="document-indexing"
      label="Index documents"
      description="Indexing uses computation and makes browsing faster. With indexing off, Xaga reads saved files, which can take longer. Text Search, Topics, Sites, Tags, Favorites, and the Inspector are unavailable."
      checked={startup !== "disabled"}
      disabled={readOnly || pending || startup === "loading"}
      onChange={(checked) => void save(checked)}
    />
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
      <SettingsSwitch
        name="reading-history"
        label="Record reading history"
        description={
          readOnly
            ? "Open this library with write access to change its reading history settings."
            : "Save reading history in this library. Turning this off pauses recording and keeps saved history."
        }
        checked={enabled ?? false}
        disabled={readOnly || pending || enabled === undefined}
        onChange={(checked) => void save(checked)}
      />
      <SettingsRow
        label="Saved reading history"
        description={
          enabled === false && hasHistory === false
            ? "No reading history is saved in this library."
            : undefined
        }
      >
        <Button
          variant="destructive"
          data-testid="clear-reading-history"
          disabled={
            readOnly ||
            pending ||
            enabled === undefined ||
            (!enabled && hasHistory !== true)
          }
          onClick={() => setConfirmClear(true)}
        >
          Clear History…
        </Button>
      </SettingsRow>
      <AlertDialog
        open={confirmClear}
        onClose={() => !pending && setConfirmClear(false)}
      >
        <DialogTitle>Clear reading history?</DialogTitle>
        <DialogContent>
          <DialogContentText>
            This library’s saved reading visits and Back/Forward history will be
            deleted. Your articles and their read status will stay. You can’t
            undo this action.
          </DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button disabled={pending} onClick={() => setConfirmClear(false)}>
            Cancel
          </Button>
          <Button
            disabled={pending || readOnly}
            data-testid="confirm-clear-reading-history"
            onClick={() => void clear()}
          >
            Clear History
          </Button>
        </DialogActions>
      </AlertDialog>
    </>
  );
}
