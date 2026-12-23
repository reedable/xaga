import { Dialog, type DialogProps } from "@mui/material";

/** What a sheet is for. It decides the width, whatever the sheet contains.
 *  - `prompt` asks one question to finish an action, such as a folder's name.
 *  - `editor` sets up or changes an item.
 *  - `report` shows a list or details to read. */
export type SheetKind = "prompt" | "editor" | "report";

/** A dialog that holds a form or a list, as a macOS sheet does. Use
 *  `AlertDialog` for a message or a yes-or-no decision. The theme lays out
 *  both. */
export function Sheet({
  kind,
  ...props
}: Omit<DialogProps, "maxWidth" | "fullWidth"> & { kind: SheetKind }) {
  return <Dialog {...props} maxWidth={false} data-sheet={kind} />;
}
