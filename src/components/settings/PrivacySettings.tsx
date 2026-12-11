import { SettingsControlLabel } from "./SettingsControlLabel";
import { Close } from "@mui/icons-material";
import {
  Alert,
  FormControlLabel,
  Switch,
  Button,
  Chip,
  IconButton,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import { useEffect, useId, useState } from "react";
import { useSettings } from "../../hooks/useSettings";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform } from "../../platform/Platform";
import css from "./PrivacySettings.module.css";

import { FetchNumber, FetchSwitch } from "./FetchSettingControls";

const DOMAIN_RE =
  /^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/i;

export function PrivacySettings() {
  const platform = usePlatform();
  const { saveSettings, refreshVersion } = useSettings();
  const { pushError } = useErrorSink();
  const [domains, setDomains] = useState<string[]>([]);
  const [input, setInput] = useState("");
  const [inputError, setInputError] = useState(false);

  useEffect(() => {
    platform.getAllowedDomains().then(setDomains).catch(pushError);
  }, [platform, pushError, refreshVersion]);

  async function handleAdd() {
    const trimmed = input.trim().toLowerCase();
    if (!DOMAIN_RE.test(trimmed) || domains.includes(trimmed)) {
      setInputError(true);
      return;
    }
    const next = [...domains, trimmed];
    if (await saveSettings(() => platform.setAllowedDomains(next))) {
      setDomains(next);
      setInput("");
      setInputError(false);
    }
  }

  async function handleRemove(domain: string) {
    const next = domains.filter((d) => d !== domain);
    if (await saveSettings(() => platform.setAllowedDomains(next)))
      setDomains(next);
  }

  return (
    <div>
      <Typography component="h1" variant="h6" gutterBottom>
        Privacy
      </Typography>

      <PrivacySwitch
        name="persistMainWindowView"
        label="Keep main window state between launches"
        get="getPersistMainWindowView"
        set="setPersistMainWindowView"
        description="Off by default. Saves main window data such as the last visible article titles and sidebar state on this Mac. Changes apply after you quit and reopen Xaga. Turning this off leaves previously saved data on disk."
      />

      <PrivacySwitch
        name="easyPrivacyEnabled"
        label="Enable EasyPrivacy"
        get="getEasyPrivacyEnabled"
        set="setEasyPrivacyEnabled"
        description="On by default. Blocks tracking requests matched by supported EasyPrivacy rules in new article loads. Turning it off allows those requests under the other loader settings."
      />

      <FetchNumber
        setting="easyPrivacyRefreshDays"
        label="EasyPrivacy update interval"
        unit="days"
        minimum={4n}
        description="Xaga checks for a new list at launch when EasyPrivacy is enabled and the interval has elapsed. The default and minimum are four days."
      />

      <FetchSwitch
        setting="refererAllowed"
        label="Send referring URLs for feed redirects"
        description="Off by default. Redirect destinations can learn the previous feed URL when enabled. May help feeds that require a referring URL. Applies to the next feed add, refresh, or import; does not change article-loader headers."
      />
      <FetchSwitch
        setting="gzipAllowed"
        label="Allow compressed feed transfers"
        description="Off by default. Advertises gzip support to feed websites, revealing another client capability in exchange for potentially smaller transfers. The feed size limit still counts decompressed bytes. Applies to the next feed add, refresh, or import; does not change article-loader compression."
      />

      <PrivacySwitch
        name="remoteImagesAllowed"
        label="Load remote images"
        get="getRemoteImagesAllowed"
        set="setRemoteImagesAllowed"
        description="Off by default. Leave this off to read the text without loading remote images through WebKit. Image hosts can use requests to track your visits. If publisher JavaScript is allowed, its network requests can still retrieve image data. Changes apply to newly opened loader windows."
      />
      <PrivacySwitch
        name="loadRemoteImage"
        label="Save article images for offline viewing"
        get="getLoadRemoteImage"
        set="setLoadRemoteImage"
        description="Requires Load remote images. Xaga can make additional requests to save article images and site icons or recover missing article images. Image hosts can recognize the resulting request pattern. Reopening an article displays images already saved in your library without requesting them again."
      />
      <PrivacySwitch
        name="publisherJavascriptAllowed"
        label="Allow publisher JavaScript"
        get="getPublisherJavascriptAllowed"
        set="setPublisherJavascriptAllowed"
        description="Off by default. Enabling this lets websites run their own scripts in the article loader. It can help display articles that need JavaScript and lets publishers run tracking scripts. Turning this off prevents publisher scripts from using IndexedDB in new loader windows. Website data already saved stays in place."
      />

      <PrivacySwitch
        name="indexedDbAllowed"
        label="Allow IndexedDB"
        get="getIndexedDbAllowed"
        set="setIndexedDbAllowed"
        description="Off by default on macOS. Enabling this lets publisher scripts in newly opened loaders use a browser database. Sites can save identifiers that link visits. Storing a WebCrypto key can trigger a macOS keychain prompt. Keep website sessions controls which sites can keep database records across visits."
      />

      <div className={css.Section}>
        <Typography
          data-testid="website-sessions"
          variant="subtitle2"
          gutterBottom
        >
          Keep website sessions
        </Typography>
        <Typography variant="body2" color="text.secondary" gutterBottom>
          By default, every browsing session is incognito — no cookies or site
          data are saved. Add domains here to keep persistent sessions (e.g. to
          stay logged in). Each domain gets its own isolated site data, which
          can include IndexedDB records if you allow IndexedDB. Persistent
          sessions require macOS 14 or later; on older systems, all sessions
          remain incognito. Changes apply when opening a new loader window;
          reopen existing windows to use the new session preference.
        </Typography>

        <div className={css.InputRow}>
          <TextField
            size="small"
            placeholder="example.com"
            value={input}
            error={inputError}
            helperText={
              inputError
                ? "Enter a valid domain not already in the list."
                : undefined
            }
            onChange={(e) => {
              setInput(e.target.value);
              setInputError(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleAdd();
            }}
            className={css.DomainInput}
          />
          <Button
            data-testid="add"
            variant="outlined"
            onClick={handleAdd}
            className={css.AddButton}
          >
            Add
          </Button>
        </div>

        {domains.length > 0 && (
          <div className={css.ChipList}>
            {domains.map((domain) => (
              <Chip
                key={domain}
                label={domain}
                deleteIcon={
                  <Tooltip title={`Remove ${domain}`}>
                    <IconButton size="small">
                      <Close fontSize="inherit" />
                    </IconButton>
                  </Tooltip>
                }
                onDelete={() => handleRemove(domain)}
                variant="outlined"
              />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function PrivacySwitch({
  name,
  label,
  description,
  get,
  set,
}: {
  name: string;
  label: string;
  description: string;
  get:
    | "getEasyPrivacyEnabled"
    | "getLoadRemoteImage"
    | "getRemoteImagesAllowed"
    | "getPublisherJavascriptAllowed"
    | "getIndexedDbAllowed"
    | "getPersistMainWindowView";
  set:
    | "setEasyPrivacyEnabled"
    | "setLoadRemoteImage"
    | "setRemoteImagesAllowed"
    | "setPublisherJavascriptAllowed"
    | "setIndexedDbAllowed"
    | "setPersistMainWindowView";
}) {
  const platform = usePlatform();
  const { saveSettings, refreshVersion } = useSettings();
  const id = useId();
  const [value, setValue] = useState<boolean | null>(null);
  const [saving, setSaving] = useState(false);
  const [loadFailed, setLoadFailed] = useState(false);

  useEffect(() => {
    let active = true;
    platform[get]()
      .then((saved) => {
        if (active) {
          setValue(saved);
          setLoadFailed(false);
        }
      })
      .catch(() => {
        if (active) {
          setValue(null);
          setLoadFailed(true);
        }
      });
    return () => {
      active = false;
    };
  }, [get, platform, refreshVersion]);

  async function handleChange(checked: boolean) {
    setSaving(true);
    try {
      if (await saveSettings(() => platform[set](checked))) setValue(checked);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className={css.Section}>
      <FormControlLabel
        control={
          <Switch
            checked={value ?? false}
            disabled={value === null || saving}
            onChange={(_, checked) => void handleChange(checked)}
            slotProps={{
              input: {
                name,
                "aria-labelledby": `${id}-label`,
                "aria-describedby": id,
              },
            }}
          />
        }
        disableTypography
        sx={{ alignItems: "flex-start" }}
        label={
          <SettingsControlLabel id={id} label={label}>
            {description}
          </SettingsControlLabel>
        }
      />
      {loadFailed && (
        <Alert severity="error">
          Could not load this preference. Reopen Settings to retry.
        </Alert>
      )}
    </div>
  );
}
