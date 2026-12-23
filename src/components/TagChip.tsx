import { Chip, type ChipProps } from "@mui/material";
import cx from "../utils/cx";
import css from "./TagChip.module.css";

/** A tag that a click turns on or off. */
export function TagChip({
  title,
  selected,
  suggested,
  ...props
}: Pick<
  ChipProps<"button">,
  "disabled" | "onClick" | "onContextMenu" | "onKeyDown"
> & {
  title: string;
  selected: boolean;
  /** Outlined with the accent: Return in the field beside it chooses it. */
  suggested?: boolean;
}) {
  return (
    <Chip
      {...props}
      label={title}
      component="button"
      type="button"
      clickable
      size="small"
      className={cx(
        css.TagChip,
        selected && css.Selected,
        suggested && !selected && css.Suggested
      )}
      aria-pressed={selected}
      color={selected ? "primary" : "default"}
      variant={selected ? "filled" : "outlined"}
    />
  );
}
