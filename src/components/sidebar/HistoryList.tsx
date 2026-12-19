import { IconButton, Tooltip } from "@mui/material";
import { usePins } from "../../providers/PinsContext";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useErrorSink } from "../../hooks/useErrorSink";
import { History, PushPin, PushPinOutlined } from "@mui/icons-material";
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
import CollectionCount from "./CollectionCount";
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
  const { pins, setPin } = usePins();
  const readOnly = useLibraryReadOnly();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { pushError } = useErrorSink();
  const { countKind } = useCollectionFilter();
  const counts = useHistoryCounts();
  const current =
    state.historyPeriod && historyCollection(state.historyPeriod).id;
  const periods: HistoryPeriod[] = [
    ...standardHistoryPeriods,
    ...years.map((year) => ({ type: "year" as const, year })),
  ];
  const rows = periods
    .map((period) => ({
      period,
      collection: historyCollection(period, counts),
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
        const pinned = pins.some(
          (pin) => pin.type === "history" && pin.id === id
        );
        const pinLabel = pinned
          ? "Remove History shortcut"
          : "Pin History collection";
        return (
          <SidebarEntity
            key={collection.id}
            testId={collection.id}
            component="div"
            collection={collection}
            icon={History}
            selected={collection.id === current}
            onSelectCollection={() => selectHistoryPeriod(period)}
            renderSecondaryAction={
              indexing
                ? () => (
                    <>
                      <CollectionCount collection={collection} />
                      <Tooltip
                        title={
                          readOnly ? "This library is read-only" : pinLabel
                        }
                      >
                        <span>
                          <IconButton
                            size="small"
                            disabled={readOnly}
                            aria-label={pinLabel}
                            data-testid={`history-pin:${id}`}
                            onClick={() =>
                              void setPin(
                                { type: "history", id },
                                !pinned
                              ).catch(pushError)
                            }
                          >
                            {pinned ? (
                              <PushPin fontSize="small" />
                            ) : (
                              <PushPinOutlined fontSize="small" />
                            )}
                          </IconButton>
                        </span>
                      </Tooltip>
                    </>
                  )
                : undefined
            }
          />
        );
      })}
    </ExpandableList>
  );
}
