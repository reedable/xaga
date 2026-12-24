import { InputLabel, Select, type SelectProps } from "@mui/material";
import { useId } from "react";
import cx from "../utils/cx";
import capsule from "./CapsuleField.module.css";
import { UpDownChevron } from "./icons/Chevrons";
import css from "./Dropdown.module.css";

export type DropdownProps<T> = Omit<
  SelectProps<T>,
  "variant" | "size" | "label"
> & {
  /** A visible label above the field. It names the control for assistive
   *  technology, so a labeled Dropdown needs no `aria-label`. */
  label?: string;
  /** The taller capsule, for choosing the collection a pane shows. The default
   *  is the regular control size, `1.5rem` tall, as a Button. */
  large?: boolean;
  /** Size the menu to its longest option instead of the field's width, for a
   *  short list under a narrow field. */
  fitMenu?: boolean;
  /** No fill of its own: the value, then the chevrons in a circle. For the
   *  trailing edge of a `SettingsRow`. */
  inline?: boolean;
};

/** Every dropdown in the app: single-choice, multiple-choice (`multiple`), or
 *  native-option (`native`). Style it here, not at call sites. CapsuleField
 *  styles the field inside it, so the capsule classes sit on a wrapper and not
 *  on the Select itself. */
export default function Dropdown<T = unknown>({
  className,
  label,
  large,
  fitMenu,
  inline,
  labelId,
  inputProps,
  native,
  MenuProps,
  ...props
}: DropdownProps<T>) {
  const id = useId();
  const nativeId = `${id}-native`;
  const labelElementId = labelId ?? `${id}-label`;
  return (
    <div
      className={cx(
        capsule.CapsuleField,
        css.Dropdown,
        !large && css.Regular,
        inline && css.Inline,
        className
      )}
    >
      {label && (
        <InputLabel
          id={labelElementId}
          htmlFor={native ? nativeId : undefined}
          className={css.Label}
          disabled={props.disabled}
        >
          {label}
        </InputLabel>
      )}
      <Select<T>
        fullWidth
        IconComponent={UpDownChevron}
        size="small"
        variant="standard"
        native={native}
        labelId={label && !native ? labelElementId : labelId}
        inputProps={
          native && label ? { id: nativeId, ...inputProps } : inputProps
        }
        MenuProps={{
          ...MenuProps,
          className: cx(css.Menu, fitMenu && css.FitMenu, MenuProps?.className),
        }}
        {...props}
      />
    </div>
  );
}
