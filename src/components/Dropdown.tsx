import {
  Select,
  SvgIcon,
  type SelectProps,
  type SvgIconProps,
} from "@mui/material";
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

/** Every single-choice dropdown in the app. Style it here, not at call sites.
 *  CapsuleField styles the field inside it, so the capsule classes sit on a
 *  wrapper and not on the Select itself. */
export default function Dropdown<T = unknown>({
  className,
  ...props
}: Omit<SelectProps<T>, "variant" | "size">) {
  return (
    <div className={cx(capsule.CapsuleField, css.Dropdown, className)}>
      <Select<T>
        fullWidth
        IconComponent={PopUpChevrons}
        size="small"
        variant="standard"
        {...props}
      />
    </div>
  );
}
