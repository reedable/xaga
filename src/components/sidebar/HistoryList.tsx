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
import { holdPlaces } from "../../utils/heldOrder";
import { useHistoryCounts } from "../../providers/HistoryCountsContext";
import { countMatching, nameMatches } from "../../utils/collectionCounts";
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
  const { countKind, heldOrder } = useCollectionFilter();
  const counts = useHistoryCounts();
  const matches = useLibraryMatches();
  const periods: HistoryPeriod[] = [
    ...standardHistoryPeriods,
    ...years.map((year) => ({ type: "year" as const, year })),
  ];
  const rows = holdPlaces(
    heldOrder,
    "history",
    periods.map((period) => ({
      ...historyCollection(period, counts),
      matchCount:
        matches && (matches.history.get(historyPeriodId(period)) ?? 0),
    })),
    ({ id }) => id,
    countKind
  ).filter(
    (collection) =>
      matchesHistoryCount(collection, countKind) ||
      nameMatches(collection.title, filter)
  );
  return (
    <ExpandableList
      section="history"
      label="History"
      isExpanded={expanded}
      onClickHeader={onToggle}
      count={countMatching(rows, countKind, filter)}
    >
      {rows.map((collection) => {
        const id = historyPeriodId(collection.historyPeriod);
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
