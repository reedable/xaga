import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { History } from "@mui/icons-material";
import useRouter from "../../hooks/useRouter";
import {
  historyCollection,
  historyPeriodId,
  standardHistoryPeriods,
  type HistoryPeriod,
} from "../../readingHistory";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useHistoryCounts } from "../../providers/HistoryCountsContext";
import { matchesCount } from "../../utils/collectionCounts";
import { useLibraryMatches } from "../../providers/LibraryMatchesContext";
import CollectionActions from "./CollectionActions";
import RowActions from "./RowActions";
import rowCss from "./RowActions.module.css";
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
  const { state, selectHistoryPeriod } = useRouter();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { countKind } = useCollectionFilter();
  const counts = useHistoryCounts();
  const matches = useLibraryMatches();
  const current =
    state.historyPeriod && historyCollection(state.historyPeriod).id;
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
        collection.title.toLowerCase().includes(filter) &&
        matchesCount(collection, countKind)
    );
  return (
    <ExpandableList
      section="history"
      label="History"
      isExpanded={expanded}
      onClickHeader={onToggle}
      count={rows.length}
      total={filter || countKind ? periods.length : undefined}
    >
      {rows.map(({ period, collection }) => {
        const id = historyPeriodId(period);
        return (
          <div key={collection.id} className={rowCss.Row}>
            <SidebarEntity
              testId={collection.id}
              component="div"
              collection={collection}
              icon={History}
              selected={collection.id === current}
              onSelectCollection={() => selectHistoryPeriod(period)}
              renderSecondaryAction={
                indexing
                  ? () => (
                      <RowActions collection={collection}>
                        <CollectionActions
                          name={collection.title}
                          target={{ type: "history", id }}
                        />
                      </RowActions>
                    )
                  : undefined
              }
            />
          </div>
        );
      })}
    </ExpandableList>
  );
}
