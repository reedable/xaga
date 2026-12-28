import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { HistoryIcon } from "../collectionIcons";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import {
  historyCollection,
  historyPeriodId,
  matchesHistoryCount,
  standardHistoryPeriods,
  type HistoryPeriod,
} from "../../readingHistory";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useHistoryCounts } from "../../providers/HistoryCountsContext";
import { nameMatches } from "../../utils/collectionCounts";
import { useLibraryMatches } from "../../providers/LibraryMatchesContext";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";
import ExpandableList from "./ExpandableList";
import SidebarEntity from "./SidebarEntity";

export default function HistoryList({
  years,
  filter,
  expanded,
  onToggle,
}: {
  years: number[];
  filter: string;
  expanded: boolean;
  onToggle: () => void;
}) {
  const { selectCollection } = useRouter();
  const { listedId } = useOpenCollection();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { countKind } = useCollectionFilter();
  const counts = useHistoryCounts();
  const matches = useLibraryMatches();
  const periods: HistoryPeriod[] = [
    ...standardHistoryPeriods,
    ...years.map((year) => ({ type: "year" as const, year })),
  ];
  const rows = periods
    .map((period) => ({
      period,
      collection: {
        ...historyCollection(period, counts),
        matchCount:
          matches && (matches.history.get(historyPeriodId(period)) ?? 0),
      },
    }))
    .filter(
      ({ collection }) =>
        matchesHistoryCount(collection, countKind) ||
        nameMatches(collection.title, filter)
    );
  return (
    <ExpandableList
      section="history"
      label="History"
      isExpanded={expanded}
      onClickHeader={onToggle}
      count={rows.length}
    >
      {rows.map(({ period, collection }) => {
        const id = historyPeriodId(period);
        return (
          <CollectionContextMenu
            key={collection.id}
            collection={collection}
            target={{ type: "history", id }}
            offerFavorite={indexing}
          >
            <SidebarEntity
              testId={collection.id}
              component="div"
              collection={collection}
              icon={HistoryIcon}
              selected={collection.id === listedId}
              onSelectCollection={selectCollection}
              renderSecondaryAction={
                indexing
                  ? () => <RowCount collection={collection} />
                  : undefined
              }
            />
          </CollectionContextMenu>
        );
      })}
    </ExpandableList>
  );
}
