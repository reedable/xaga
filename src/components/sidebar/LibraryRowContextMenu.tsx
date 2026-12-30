import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import type { ReactNode } from "react";
import { IMPORTED } from "../../collections";
import { useClearImported } from "../../hooks/useClearImported";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { Collection } from "../../types";
import type { Counted } from "../../utils/collectionCounts";
import {
  useListFilteredItems,
  useMarkCollectionRead,
} from "./useMarkCollectionRead";
import { useRowContextMenu } from "./useRowContextMenu";

/** The row of All Items or Imported, which has no form and cannot be a favorite. */
export default function LibraryRowContextMenu({
  collection,
  children,
}: {
  collection: Collection & Partial<Counted>;
  children: ReactNode;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const { bind, close, menuProps } = useRowContextMenu();
  const markAllRead = useMarkCollectionRead(collection, close);
  const readOnly = useLibraryReadOnly();
  const { filter } = useCollectionFilter();
  const listFiltered = useListFilteredItems();
  const { prepare, busy, dialog } = useClearImported({
    readOnly,
    listIds: async () => {
      const signal = new AbortController().signal;
      const items = await listFiltered(IMPORTED, filter, signal);
      return items.map(({ id }) => id);
    },
  });
  return (
    <>
      <li {...bind(undefined)}>{children}</li>
      <Menu {...menuProps} transitionDuration={animate ? "auto" : 0}>
        <MenuItem {...markAllRead} />
        {collection.id === IMPORTED.id && (
          <MenuItem
            data-testid="imported-row-clear"
            disabled={readOnly || busy}
            onClick={() => {
              close();
              void prepare();
            }}
          >
            Clear All Imported…
          </MenuItem>
        )}
      </Menu>
      {dialog}
    </>
  );
}
