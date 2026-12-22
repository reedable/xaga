import type { Counted } from "../../utils/collectionCounts";
import CollectionCount from "./CollectionCount";
import css from "./RowActions.module.css";

/** A collection row's count, which stays visible on hover. */
export default function RowCount({ collection }: { collection: Counted }) {
  return (
    <span className={css.Actions}>
      <CollectionCount collection={collection} />
    </span>
  );
}
