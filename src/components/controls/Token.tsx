import type { ComponentProps } from "react";
import cx from "../../utils/cx";
import { CloseIcon } from "../icons/CloseIcon";
import css from "./Token.module.css";

/** A chosen value inside a field, as in a macOS token field. It takes the item
 *  props of a MUI `Autocomplete`, which moves between tokens with the arrow
 *  keys and removes one with Delete. */
export function Token({
  label,
  disabled,
  onDelete,
  className,
  ...props
}: Omit<ComponentProps<"span">, "children"> & {
  label: string;
  disabled?: boolean;
  onDelete: (event: unknown) => void;
}) {
  return (
    <span
      {...props}
      className={cx(css.Token, className)}
      aria-disabled={disabled || undefined}
    >
      <span className={css.Label}>{label}</span>
      {!disabled && (
        <button
          type="button"
          className={css.Remove}
          // The keyboard removes the token itself.
          tabIndex={-1}
          aria-label={`Remove ${label}`}
          onClick={(event) => {
            event.stopPropagation();
            onDelete(event);
          }}
        >
          <CloseIcon className={css.RemoveIcon} />
        </button>
      )}
    </span>
  );
}
