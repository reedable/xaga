import { useId, type ReactNode } from "react";
import cx from "../../utils/cx";
import css from "./DialogForm.module.css";
import fields from "./RegularFields.module.css";

/** The fields of a dialog, one `FormRow` each, laid out as in Mail's settings.
 *  Any other child, such as an error, spans both columns. */
export function DialogForm({ children }: { children: ReactNode }) {
  return <div className={cx(css.Form, fields.Fields)}>{children}</div>;
}

/** A label at the leading side of its control. A single field takes `id`; any
 *  other control is named by `labelId`. `startsGroup` sets the row apart from
 *  the one before it: use it where the subject changes, and around a row with
 *  more than one line of controls. */
export function FormRow({
  label,
  startsGroup,
  children,
}: {
  label: string;
  startsGroup?: boolean;
  children: (ids: { id: string; labelId: string }) => ReactNode;
}) {
  const id = useId();
  const labelId = `${id}-label`;
  return (
    <div className={css.Row} data-starts-group={startsGroup ? "" : undefined}>
      <label id={labelId} htmlFor={id} className={css.Label}>
        {label}
      </label>
      <div className={css.Control}>{children({ id, labelId })}</div>
    </div>
  );
}

/** Text in a `FormRow` that can be selected but not edited. Long text scrolls in
 *  place, so that it leaves the rest of the dialog in view. */
export function FormText({
  id,
  labelId,
  children,
}: {
  id: string;
  labelId: string;
  children: ReactNode;
}) {
  return (
    <div
      id={id}
      role="group"
      aria-labelledby={labelId}
      // The keyboard scrolls only what it can focus.
      tabIndex={0}
      className={css.Text}
    >
      {children}
    </div>
  );
}

/** Small text below a control in a `FormRow`, explaining it or the current
 *  choice. Point the control's `aria-describedby` at `id`. */
export function FormHelp({
  id,
  children,
}: {
  id: string;
  children: ReactNode;
}) {
  return (
    <div id={id} className={css.Help}>
      {children}
    </div>
  );
}
