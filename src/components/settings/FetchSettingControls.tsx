import { SettingsSwitch } from "../controls/SettingsGroup";
import { bytesToMib, mibToBytes } from "./mib";
import { useState } from "react";
import type { FetchSettings } from "../../platform/fetchSettings";
import { useFetchSettings } from "./useFetchSettings";
import { NumericSetting } from "./NumericSetting";

type BooleanSetting = {
  [K in keyof FetchSettings]: FetchSettings[K] extends boolean ? K : never;
}[keyof FetchSettings];
type NumberSetting = Exclude<keyof FetchSettings, BooleanSetting>;

export function FetchSwitch({
  setting,
  label,
  description,
}: {
  setting: BooleanSetting;
  label: string;
  description: string;
}) {
  const { settings, save } = useFetchSettings();
  const [saving, setSaving] = useState(false);
  return (
    <SettingsSwitch
      name={setting}
      label={label}
      description={description}
      checked={settings?.[setting] ?? false}
      disabled={!settings || saving}
      onChange={async (value) => {
        setSaving(true);
        try {
          await save({ setting, value });
        } finally {
          setSaving(false);
        }
      }}
    />
  );
}

export function FetchNumber({
  setting,
  ...props
}: {
  setting: NumberSetting;
  label: string;
  description: string;
  unit: string;
  minimum?: bigint;
  maximum?: bigint;
}) {
  const { settings, save } = useFetchSettings();
  return (
    <NumericSetting
      {...props}
      name={setting}
      conversion={
        setting === "feedMaxBodyBytes"
          ? {
              format: bytesToMib,
              parse: mibToBytes,
              error:
                "Enter MiB within the supported range, equal to a whole number of bytes.",
            }
          : undefined
      }
      savedValue={settings?.[setting] ?? null}
      saveValue={(value) => save({ setting, value })}
    />
  );
}
