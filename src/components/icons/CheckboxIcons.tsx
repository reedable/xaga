import { Icon } from "./Icon";
import { CHECKMARK } from "./checkmark";
import css from "./CheckboxIcons.module.css";

/** The macOS checkbox: a 16 pt rounded square, filled in every state. The theme
 *  gives these icons to every MUI `Checkbox`. */
function Box({ mark }: { mark?: string }) {
  return (
    <Icon className={css.Box} viewBox="0 0 16 16">
      <rect
        className={mark ? css.On : css.Off}
        x="0.5"
        y="0.5"
        width="15"
        height="15"
        rx="3.75"
      />
      {mark && <path className={css.Mark} d={mark} />}
    </Icon>
  );
}

export function CheckboxOffIcon() {
  return <Box />;
}

export function CheckboxOnIcon() {
  return <Box mark={CHECKMARK} />;
}

export function CheckboxMixedIcon() {
  return <Box mark="M4.5 8h7" />;
}
