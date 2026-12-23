import { Dialog, type DialogProps } from "@mui/material";

/** A dialog that tells the user something, or asks them to confirm or choose,
 *  as a macOS alert does. Use `Sheet` for one that holds a form or a list.
 *  `detailed` is for a message that needs explaining. The theme lays out both. */
export function AlertDialog({
  detailed,
  ...props
}: Omit<DialogProps, "maxWidth" | "fullWidth"> & { detailed?: boolean }) {
  return (
    <Dialog
      {...props}
      maxWidth={false}
      data-alert={detailed ? "detailed" : ""}
    />
  );
}
