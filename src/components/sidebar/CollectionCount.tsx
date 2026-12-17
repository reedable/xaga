import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { readCount, type Counted } from "../../utils/collectionCounts";
import css from "./CollectionCount.module.css";

/** The count for the current filter. Nothing is shown for zero or under All. */
export default function CollectionCount({
  collection,
}: {
  collection: Counted;
}) {
  const { countKind } = useCollectionFilter();
  const count = readCount(collection, countKind);
  if (!count) return null;
  return (
    <span data-collection-count={count} className={css.CollectionCount}>
      {count}
    </span>
  );
}
