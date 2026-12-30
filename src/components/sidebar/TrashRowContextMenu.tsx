import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import type { ReactNode } from "react";
import { useEmptyTrash } from "../../hooks/useEmptyTrash";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import useRouter from "../../hooks/useRouter";
import { useRowContextMenu } from "./useRowContextMenu";

/** The row of Trash, whose menu offers what its list's footer does. */
export default function TrashRowContextMenu({
  children,
}: {
  children: ReactNode;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { clearDeletedArticle } = useRouter();
  const { bind, close, menuProps } = useRowContextMenu();
  const { prepare, busy, dialog } = useEmptyTrash({
    readOnly,
    onDeleted: clearDeletedArticle,
  });
  return (
    <>
      <li {...bind(undefined)}>{children}</li>
      <Menu {...menuProps} transitionDuration={animate ? "auto" : 0}>
        <MenuItem
          data-testid="trash-row-empty"
          disabled={readOnly || busy}
          onClick={() => {
            close();
            void prepare();
          }}
        >
          Empty Trash…
        </MenuItem>
      </Menu>
      {dialog}
    </>
  );
}
