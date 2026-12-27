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
  allowDelete = false,
}: {
  color: string | null;
  /** What the color belongs to, and what the trash can deletes. */
  record: "Highlight" | "Bookmark";
  /** Whether a comment is deleted with the record. */
  hasComment?: boolean;
  onChange: (color: string | null) => void;
  disabled?: boolean;
  allowDelete?: boolean;
}) {
  const [pendingDelete, setPendingDelete] = useState(false);
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const deleteRecord = () => {
    onChange(null);
    setPendingDelete(false);
  };
  const deleteLabel = `Delete ${record.toLowerCase()}…`;
  return (
    <div
      className={cx(
        css.ColorRow,
        pendingDelete && css.DeletePending,
        pendingDelete && hasComment && css.NamesComment
      )}
    >
      <div className={cx(css.SwatchTarget, css.Delete)}>
        <span title={deleteLabel}>
          <IconButton
            data-testid="delete-marking"
            className={css.DeleteButton}
            aria-label={deleteLabel}
            disabled={disabled || (color === null && !allowDelete)}
            onClick={() =>
              pendingDelete ? deleteRecord() : setPendingDelete(true)
            }
          >
            <TrashSymbol />
          </IconButton>
        </span>

        <Collapse
          in={pendingDelete}
          orientation="horizontal"
          timeout={animate ? 200 : 0}
          easing="ease-in-out"
        >
          <Button
            data-testid="confirm-delete-marking"
            variant="destructive"
            disableRipple
            sx={{ transition: "none" }}
            disabled={disabled || !pendingDelete}
            tabIndex={pendingDelete ? 0 : -1}
            onClick={deleteRecord}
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
              setPendingDelete(false);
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
