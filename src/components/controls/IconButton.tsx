import {
  IconButton as MuiIconButton,
  type IconButtonProps,
} from "@mui/material";

/** The one IconButton. Its size comes from the theme in
 *  `src/theme/appTheme.ts`; do not import MUI's IconButton directly. */
export function IconButton(props: IconButtonProps) {
  return <MuiIconButton {...props} />;
}
