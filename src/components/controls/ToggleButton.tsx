import {
  ToggleButton as MuiToggleButton,
  ToggleButtonGroup as MuiToggleButtonGroup,
  type ToggleButtonGroupProps,
  type ToggleButtonProps,
} from "@mui/material";

/** The one ToggleButton. Its size comes from the theme in
 *  `src/theme/appTheme.ts`; do not import MUI's ToggleButton directly. */
export function ToggleButton(props: ToggleButtonProps) {
  return <MuiToggleButton {...props} />;
}

export function ToggleButtonGroup(props: ToggleButtonGroupProps) {
  return <MuiToggleButtonGroup {...props} />;
}
