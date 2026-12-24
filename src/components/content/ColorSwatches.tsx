import { Collapse, useMediaQuery } from "@mui/material";
import { Button } from "../controls/Button";
import { IconButton } from "../controls/IconButton";
import { SwatchButton } from "../controls/SwatchButton";
import { useState } from "react";
import { COLOR_NAMES } from "../../colors";
import colorCss from "../../colors.module.css";
import cx from "../../utils/cx";
import { TrashSymbol } from "../icons/TrashSymbol";
import css from "./AnnotationTooltip.module.css";

/** Shared palette for passage highlights and whole-article markings. */
export function ColorSwatches({
  color,
  record,
  hasComment = false,
  onChange,
  disabled = false,
  allowRemove = false,
}: {
  color: string | null;
  /** What the color belongs to, and what the trash can deletes. */
  record: "Highlight" | "Bookmark";
  /** Whether a comment is deleted with the record. */
  hasComment?: boolean;
  onChange: (color: string | null) => void;
  disabled?: boolean;
  allowRemove?: boolean;
}) {
  const [pendingRemove, setPendingRemove] = useState(false);
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const remove = () => {
    onChange(null);
    setPendingRemove(false);
  };
  const deleteLabel = `Delete ${record.toLowerCase()}…`;
  return (
    <div
      className={cx(
        css.ColorRow,
        pendingRemove && css.RemovePending,
        pendingRemove && hasComment && css.NamesComment
      )}
    >
      <div className={cx(css.SwatchTarget, css.Remove)}>
        <span title={deleteLabel}>
          <IconButton
            data-testid="remove-marking"
            className={css.RemoveButton}
            aria-label={deleteLabel}
            disabled={disabled || (color === null && !allowRemove)}
            onClick={() => (pendingRemove ? remove() : setPendingRemove(true))}
          >
            <TrashSymbol />
          </IconButton>
        </span>

        <Collapse
          in={pendingRemove}
          orientation="horizontal"
          timeout={animate ? 200 : 0}
          easing="ease-in-out"
        >
          <Button
            data-testid="confirm-remove"
            variant="destructive"
            disableRipple
            sx={{ transition: "none" }}
            disabled={disabled || !pendingRemove}
            tabIndex={pendingRemove ? 0 : -1}
            onClick={remove}
          >
            Delete {record}
            {hasComment && " and Comment"}
          </Button>
        </Collapse>
      </div>
      {COLOR_NAMES.map((name) => (
        <div
          key={name}
          className={cx(css.SwatchTarget, name === color && css.SelectedTarget)}
        >
          <SwatchButton
            title={name}
            className={css.SwatchButton}
            data-color={name}
            aria-label={name}
            aria-pressed={color === name}
            disabled={disabled}
            onClick={() => {
              setPendingRemove(false);
              onChange(name);
            }}
          >
            <span
              className={cx(
                css.Swatch,
                colorCss[name],
                name === color && css.Selected
              )}
            />
          </SwatchButton>
        </div>
      ))}
    </div>
  );
}
