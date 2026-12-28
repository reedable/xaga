import { Menu, MenuItem, useMediaQuery } from "@mui/material";
import type { ReactNode } from "react";
import type { Collection } from "../../types";
import type { Counted } from "../../utils/collectionCounts";
import { useMarkCollectionRead } from "./useMarkCollectionRead";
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
  return (
    <>
      <li {...bind(undefined)}>{children}</li>
      <Menu {...menuProps} transitionDuration={animate ? "auto" : 0}>
        <MenuItem {...markAllRead} />
      </Menu>
    </>
  );
}
