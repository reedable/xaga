import type { ReactNode } from "react";
import type { Counted } from "../../utils/collectionCounts";
import CollectionCount from "./CollectionCount";
import css from "./RowActions.module.css";

/** A row's count, and the actions button that takes its place. */
export default function RowActions({
  collection,
  children,
}: {
  collection: Counted;
  children: ReactNode;
}) {
  return (
    <span className={css.Actions}>
      <span className={css.Count}>
        <CollectionCount collection={collection} />
      </span>
      {children}
    </span>
  );
}
