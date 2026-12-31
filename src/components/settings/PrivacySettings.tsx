import { CloseIcon } from "../icons/CloseIcon";
import { LITERAL_INPUT } from "../../utils/literalInput";
import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  TextField,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { AlertDialog } from "../controls/AlertDialog";
import { Button } from "../controls/Button";
import { IconButton } from "../controls/IconButton";
import {
  SettingsGroup,
  SettingsRow,
  SettingsSwitch,
} from "../controls/SettingsGroup";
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
  const [removing, setRemoving] = useState<string>();
  const id = useId();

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
    setRemoving(undefined);
    const next = domains.filter((d) => d !== domain);
    if (await saveSettings(() => platform.setAllowedDomains(next)))
      setDomains(next);
  }

  return (
    <div>
      <SettingsGroup>
        <PrivacySwitch
          name="persistMainWindowView"
          label="Keep main window state between launches"
          get="getPersistMainWindowView"
          set="setPersistMainWindowView"
          description="Off by default. Saves main window data such as the last visible article titles and sidebar state on this Mac. Changes apply after you quit and reopen Xaga. Turning this off deletes the saved data, by the next launch if the main window is using it."
        />
      </SettingsGroup>

      <SettingsGroup title="Tracking">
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
      </SettingsGroup>

      <SettingsGroup title="Feeds">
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
      </SettingsGroup>

      <SettingsGroup title="Articles">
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
          description="Requires Load remote images. Xaga saves the images that a page has already downloaded. It can make additional requests for site icons and missing article images. Image hosts can recognize the resulting request pattern. Reopening an article displays images already saved in your library without requesting them again."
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
      </SettingsGroup>

      <SettingsGroup
        title="Keep website sessions"
        titleTestId="website-sessions"
        description="By default, every browsing session is incognito — no cookies or site data are saved. Add domains here to keep persistent sessions (e.g. to stay logged in). Removing a domain deletes its cookies and site data right away, or when you close the loader window using it. Each domain gets its own isolated site data, which can include IndexedDB records if you allow IndexedDB. Persistent sessions require macOS 14 or later; on older systems, all sessions remain incognito. Changes apply when opening a new loader window; reopen existing windows to use the new session preference."
      >
        {domains.map((domain) => (
          <SettingsRow key={domain} label={domain}>
            <IconButton
              title={`Remove ${domain}…`}
              size="small"
              onClick={() => setRemoving(domain)}
            >
              <CloseIcon small />
            </IconButton>
          </SettingsRow>
        ))}
        <SettingsRow
          label="Add a website"
          htmlFor={`${id}-domain`}
          descriptionId={`${id}-domain-error`}
          error={
            inputError
              ? "Enter a valid domain not already in the list."
              : undefined
          }
        >
          <TextField
            id={`${id}-domain`}
            className={css.DomainInput}
            size="small"
            placeholder="example.com"
            value={input}
            error={inputError}
            slotProps={{
              htmlInput: {
                ...LITERAL_INPUT,
                "aria-describedby": inputError
                  ? `${id}-domain-error`
                  : undefined,
              },
            }}
            onChange={(e) => {
              setInput(e.target.value);
              setInputError(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleAdd();
            }}
          />
          <Button data-testid="add" onClick={handleAdd}>
            Add
          </Button>
        </SettingsRow>
      </SettingsGroup>
      {removing !== undefined && (
        <AlertDialog
          open
          onClose={() => setRemoving(undefined)}
          aria-labelledby={`${id}-remove-title`}
          aria-describedby={`${id}-remove-text`}
        >
          <DialogTitle id={`${id}-remove-title`}>
            Remove “{removing}” from Keep website sessions?
          </DialogTitle>
          <DialogContent>
            <DialogContentText id={`${id}-remove-text`}>
              Its cookies and site data will be deleted, and you may need to
              sign in again. Articles from this website will stay in your
              library. You can’t undo this action.
            </DialogContentText>
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setRemoving(undefined)}>Cancel</Button>
            <Button
              data-testid="confirm-remove-website"
              onClick={() => void handleRemove(removing)}
            >
              Remove Website
            </Button>
          </DialogActions>
        </AlertDialog>
      )}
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
    <SettingsSwitch
      name={name}
      label={label}
      description={
        loadFailed ? (
          <>
            {description}
            <Alert severity="error">
              Could not load this preference. Reopen Settings to retry.
            </Alert>
          </>
        ) : (
          description
        )
      }
      checked={value ?? false}
      disabled={value === null || saving}
      onChange={(checked) => void handleChange(checked)}
    />
  );
}
