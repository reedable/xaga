import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import {
  formatCount,
  readCount,
  type Counted,
} from "../../utils/collectionCounts";
import cx from "../../utils/cx";
import css from "./CollectionCount.module.css";

/**
 * The count for the current filter, or the article count under All. Nothing is
 * shown for zero or while the index cannot supply counts.
 */
export default function CollectionCount({
  collection,
}: {
  collection: Counted;
}) {
  const { countKind, countAll, libraryFiltering } = useCollectionFilter();
  const count = countKind
    ? readCount(collection, countKind)
    : countAll && !collection.countPending
      ? collection.entryCount
      : undefined;
  if (!count) return null;
  return (
    <span
      data-collection-count={count}
      className={cx(css.CollectionCount, libraryFiltering && css.Matching)}
    >
      {formatCount(count)}
    </span>
  );
}

/**
 * The number of articles in All items, shown under All with no library filter.
 * Zero is shown. Nothing is shown while the count is unavailable.
 */
export function ArticleCount({ count }: { count: number | undefined }) {
  const { countKind } = useCollectionFilter();
  if (countKind !== null || count === undefined) return null;
  return (
    <span data-collection-count={count} className={css.CollectionCount}>
      {formatCount(count)}
    </span>
  );
}
