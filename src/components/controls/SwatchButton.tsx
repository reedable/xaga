import { ButtonBase, type ButtonBaseProps } from "@mui/material";
import cx from "../../utils/cx";
import css from "./SwatchButton.module.css";

/** The one round color-swatch button. Callers size it and draw the swatch
 *  inside; the round shape, focus ring, and disabled look live here. */
export function SwatchButton({ className, ...props }: ButtonBaseProps) {
  return (
    <ButtonBase
      disableRipple
      {...props}
      className={cx(css.Swatch, className)}
    />
  );
}
