import {
  InputLabel,
  Select,
  SvgIcon,
  type SelectProps,
  type SvgIconProps,
} from "@mui/material";
import { useId } from "react";
import cx from "../utils/cx";
import capsule from "./CapsuleField.module.css";
import css from "./Dropdown.module.css";

/** The macOS pop-up button's indicator: a choice among values, not a menu of
 *  actions, which would use a single down chevron. */
function PopUpChevrons(props: SvgIconProps) {
  return (
    <SvgIcon {...props} viewBox="0 0 24 24">
      <path
        d="M7.5 9.5 12 5.5l4.5 4M7.5 14.5l4.5 4 4.5-4"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </SvgIcon>
  );
}

export type DropdownProps<T> = Omit<
  SelectProps<T>,
  "variant" | "size" | "label"
> & {
  /** A visible label above the field. It names the control for assistive
   *  technology, so a labeled Dropdown needs no `aria-label`. */
  label?: string;
  /** The regular control size, `1.5rem` tall with `0.8125rem` text, as a
   *  Button. The default is the larger field used by form dropdowns. */
  compact?: boolean;
  /** Size the menu to its longest option instead of the field's width, for a
   *  short list under a narrow field. */
  fitMenu?: boolean;
};

/** Every dropdown in the app: single-choice, multiple-choice (`multiple`), or
 *  native-option (`native`). Style it here, not at call sites. CapsuleField
 *  styles the field inside it, so the capsule classes sit on a wrapper and not
 *  on the Select itself. */
export default function Dropdown<T = unknown>({
  className,
  label,
  compact,
  fitMenu,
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
        compact && css.Compact,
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
        IconComponent={PopUpChevrons}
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
