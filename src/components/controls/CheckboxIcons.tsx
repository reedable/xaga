import { SvgIcon, type SvgIconProps } from "@mui/material";
import { CHECKMARK } from "./checkmark";
import css from "./CheckboxIcons.module.css";

/** The macOS checkbox: a 16 pt rounded square, filled in every state. The theme
 *  gives these icons to every MUI `Checkbox`. */
function Box({ mark, ...props }: SvgIconProps & { mark?: string }) {
  return (
    <SvgIcon {...props} viewBox="0 0 16 16" sx={{ fontSize: "1rem" }}>
      <rect
        className={mark ? css.On : css.Off}
        x="0.5"
        y="0.5"
        width="15"
        height="15"
        rx="3.75"
      />
      {mark && <path className={css.Mark} d={mark} />}
    </SvgIcon>
  );
}

export function CheckboxOffIcon(props: SvgIconProps) {
  return <Box {...props} />;
}

export function CheckboxOnIcon(props: SvgIconProps) {
  return <Box {...props} mark={CHECKMARK} />;
}

export function CheckboxMixedIcon(props: SvgIconProps) {
  return <Box {...props} mark="M4.5 8h7" />;
}
