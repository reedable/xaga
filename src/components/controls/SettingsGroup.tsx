import { Switch } from "@mui/material";
import { useId, type ReactNode } from "react";
import cx from "../../utils/cx";
import fields from "./RegularFields.module.css";
import css from "./SettingsGroup.module.css";

/** A rounded group of `SettingsRow`s, as in System Settings on macOS, with an
 *  optional title and description above it. */
export function SettingsGroup({
  title,
  titleTestId,
  description,
  children,
}: {
  title?: string;
  titleTestId?: string;
  description?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className={css.Section}>
      {title && (
        <div className={css.Heading}>
          <h2 className={css.Title} data-testid={titleTestId}>
            {title}
          </h2>
          {description && <p className={css.Description}>{description}</p>}
        </div>
      )}
      <div className={cx(css.Group, fields.Fields)}>{children}</div>
    </section>
  );
}

/** One setting: its name and optional description, with its control at the
 *  trailing edge. Tie the text to the control with `labelId` and
 *  `descriptionId`, or `htmlFor` for a text field. `error` replaces the
 *  description. */
export function SettingsRow({
  label,
  labelId,
  htmlFor,
  description,
  descriptionId,
  error,
  children,
}: {
  label: string;
  labelId?: string;
  htmlFor?: string;
  description?: ReactNode;
  descriptionId?: string;
  error?: ReactNode;
  children: ReactNode;
}) {
  const help = error ?? description;
  return (
    <div className={css.Row}>
      <div className={css.Text}>
        {htmlFor ? (
          <label id={labelId} htmlFor={htmlFor}>
            {label}
          </label>
        ) : (
          <div id={labelId}>{label}</div>
        )}
        {help && (
          <div
            id={descriptionId}
            className={css.Description}
            data-error={error ? "" : undefined}
          >
            {help}
          </div>
        )}
      </div>
      <div className={css.Control}>{children}</div>
    </div>
  );
}

/** A `SettingsRow` whose control is a switch: one setting, on or off. */
export function SettingsSwitch({
  name,
  label,
  description,
  error,
  checked,
  disabled,
  onChange,
}: {
  name: string;
  label: string;
  description?: ReactNode;
  error?: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  return (
    <SettingsRow
      label={label}
      labelId={`${id}-label`}
      description={description}
      descriptionId={`${id}-help`}
      error={error}
    >
      <Switch
        checked={checked}
        disabled={disabled}
        onChange={(_, value) => onChange(value)}
        slotProps={{
          input: {
            name,
            role: "switch",
            "aria-labelledby": `${id}-label`,
            "aria-describedby":
              (error ?? description) ? `${id}-help` : undefined,
          },
        }}
      />
    </SettingsRow>
  );
}
