import { useState } from "react";
import cx from "../utils/cx";
import { IconButton } from "./controls/IconButton";
import { RefreshIcon } from "./icons/RefreshIcon";
import css from "./RefreshLibraryButton.module.css";

/** Refreshes the library, in the Sidebar and in the List View. Its icon turns
 *  while the library refreshes, and completes its turn at the end. */
export function RefreshLibraryButton({
  refreshing,
  readOnly = false,
  disabled = false,
  onClick,
  "data-testid": testId,
}: {
  refreshing: boolean;
  /** Disables the button, because the library cannot change. */
  readOnly?: boolean;
  /** Disables the button until the refresh ends. */
  disabled?: boolean;
  onClick: () => void;
  "data-testid": string;
}) {
  const [turning, setTurning] = useState(refreshing);
  if (refreshing && !turning) setTurning(true);

  return (
    // A disabled button shows no tooltip of its own.
    <span
      className={css.RefreshLibrary}
      title={
        readOnly
          ? "This library is read-only"
          : disabled
            ? "Refresh in progress…"
            : "Refresh library"
      }
      onAnimationIteration={() => {
        if (!refreshing) setTurning(false);
      }}
    >
      <IconButton
        data-testid={testId}
        size="large"
        aria-label="Refresh library"
        disabled={readOnly || disabled}
        onClick={onClick}
      >
        <RefreshIcon small className={cx(css.Icon, turning && css.Turning)} />
      </IconButton>
    </span>
  );
}
