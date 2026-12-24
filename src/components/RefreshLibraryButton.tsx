import { RefreshButton } from "./controls/RefreshButton";
import css from "./RefreshLibraryButton.module.css";

/** Refreshes the library, in the Sidebar and in the List View. */
export function RefreshLibraryButton({
  readOnly = false,
  disabled = false,
  ...props
}: {
  refreshing: boolean;
  /** Disables the button, because the library cannot change. */
  readOnly?: boolean;
  /** Disables the button until the refresh ends. */
  disabled?: boolean;
  onClick: () => void;
  "data-testid": string;
}) {
  return (
    <RefreshButton
      {...props}
      className={css.RefreshLibrary}
      size="large"
      refreshingColor="var(--accent)"
      disabled={readOnly || disabled}
      aria-label="Refresh library"
      title={
        readOnly
          ? "This library is read-only"
          : disabled
            ? "Refresh in progress…"
            : "Refresh library"
      }
    />
  );
}
