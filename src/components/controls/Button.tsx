import { Button as MuiButton, type ButtonProps } from "@mui/material";

/** The one Button. Its size, shape, and behavior come from the theme in
 *  `src/theme/appTheme.ts`; do not import MUI's Button directly. */
export function Button(props: ButtonProps) {
  return <MuiButton {...props} />;
}
