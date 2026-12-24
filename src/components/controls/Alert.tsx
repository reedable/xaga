import type { ComponentProps, ReactNode } from "react";
import cx from "../../utils/cx";
import { CloseIcon } from "../icons/CloseIcon";
import { InfoIcon } from "../icons/InfoIcon";
import { WarningCircleIcon, WarningTriangleIcon } from "../icons/WarningIcons";
import css from "./Alert.module.css";
import { IconButton } from "./IconButton";

const ICONS = {
  error: WarningCircleIcon,
  warning: WarningTriangleIcon,
  info: InfoIcon,
};

export type AlertSeverity = keyof typeof ICONS;

/** A message within a view. Only its icon has the color of the severity. For a
 *  decision, or a message to acknowledge, use `AlertDialog`. */
export function Alert({
  severity,
  heading,
  action,
  notification,
  onClose,
  className,
  children,
  ...props
}: ComponentProps<"div"> & {
  severity: AlertSeverity;
  heading?: ReactNode;
  /** A button after the message. */
  action?: ReactNode;
  /** A raised panel over the window, for the child of a `Snackbar`. */
  notification?: boolean;
  /** Shows a close button. */
  onClose?: () => void;
}) {
  const Icon = ICONS[severity];
  return (
    <div
      role="alert"
      {...props}
      className={cx(css.Alert, notification && css.Notification, className)}
      data-severity={severity}
    >
      <Icon className={css.Icon} />
      <div className={css.Message}>
        {heading && <div className={css.Heading}>{heading}</div>}
        {children}
      </div>
      {action}
      {onClose && (
        <IconButton
          title="Close"
          aria-label="Close"
          size="small"
          data-testid="dismiss-notification"
          onClick={onClose}
        >
          <CloseIcon small />
        </IconButton>
      )}
    </div>
  );
}
