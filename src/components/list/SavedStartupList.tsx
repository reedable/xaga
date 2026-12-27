import { ListItemButton, ListItemText, Typography } from "@mui/material";
import { Button } from "../controls/Button";
import {
  GroupedVirtuoso,
  Virtuoso,
  type ListRange,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useId, useMemo, useRef } from "react";
import colorCss from "../../colors.module.css";
import cx from "../../utils/cx";
import { displayTitle, visibleText } from "../../text/displayText";
import formatDate from "../../utils/formatDate";
import { DateHeading } from "./DateHeading";
import { useLocalDay } from "../../hooks/useLocalDay";
import { groupByLocalDay, groupByListedDay, isDateOrdered } from "./dateGroups";
import Quotes from "../Quotes";
import { IMPORTED, TRASH } from "../../collections";
import { historyPeriodOf } from "../../readingHistory";
import css from "./EntityList.module.css";
import type { StartupView } from "./useRestoreStartupView";

type Row = StartupView["rows"][number];

export function SavedStartupList({
  snapshot,
  selectedId,
  onRangeChanged,
  retry,
  apply,
  onOpen,
}: {
  snapshot: StartupView;
  selectedId?: string;
  onRangeChanged: (range: ListRange) => void;
  retry?: () => void;
  apply?: () => void;
  onOpen: (row: Row) => void;
}) {
  const label = useId();
  const list = useRef<VirtuosoHandle>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const selected =
    selectedId ??
    snapshot.selection?.annotationId ??
    snapshot.selection?.articleId;
  const tabStop = snapshot.rows.some(({ id }) => id === selectedId)
    ? selectedId
    : snapshot.anchor;

  const { route, topicSort } = snapshot;
  const today = useLocalDay();
  const groups = useMemo(() => {
    if (historyPeriodOf(route.collectionId))
      return groupByListedDay(
        snapshot.rows,
        ({ visitedAt }) => visitedAt,
        today
      );
    if (route.collectionId === IMPORTED.id)
      return groupByListedDay(
        snapshot.rows,
        ({ importedAt }) => importedAt,
        today
      );
    return isDateOrdered({
      article: !!route.entryId,
      trash: route.collectionId === TRASH.id,
      // Only a Topic saves its sort.
      topic: !!topicSort,
      topicSort,
    })
      ? groupByLocalDay(
          snapshot.rows,
          (row) => (row.date ? new Date(row.date) : null),
          today
        )
      : undefined;
  }, [today, route, topicSort, snapshot.rows]);
  const renderRow = (index: number, row: Row) => (
    <div className={css.ListEntity}>
      <ListItemButton
        ref={(node) => {
          if (node) nodes.current.set(row.id, node);
          else nodes.current.delete(row.id);
        }}
        className={cx(
          css.ListItemButton,
          row.kind === "entry" && css.ArticleItem,
          row.kind === "entry" && row.color && css.Bookmarked,
          row.kind === "entry" && row.color && colorCss[row.color]
        )}
        selected={selected === row.id}
        tabIndex={tabStop === row.id ? 0 : -1}
        onClick={() => onOpen(row)}
        onKeyDown={(event) => {
          if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
            return;
          const offset =
            event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
          const next = offset && snapshot.rows[index + offset];
          if (!next) return;
          event.preventDefault();
          onOpen(next);
          list.current?.scrollIntoView({
            index: index + offset,
            done: () => nodes.current.get(next.id)?.focus(),
          });
        }}
      >
        <ListItemText
          primary={
            <Quotes quoted={row.kind === "annotation"} color={row.color}>
              {displayTitle({ __kind: row.kind, title: row.title })}
            </Quotes>
          }
          secondary={[
            row.date &&
              formatDate({
                id: row.id,
                title: row.title,
                createdAt: row.date,
              }),
            row.host && visibleText(row.host),
            row.unread && "Unread",
            row.trashed && "In Trash",
          ]
            .filter(Boolean)
            .join(" • ")}
          slotProps={{
            primary: { className: css.Primary },
            secondary: { className: css.Secondary },
          }}
        />
      </ListItemButton>
    </div>
  );

  return (
    <>
      <Typography
        id={label}
        role="status"
        variant="body2"
        className={css.SavedViewStatus}
      >
        Saved view
      </Typography>
      {retry && (
        <div className={css.SavedViewStatus}>
          <Typography role="status" variant="body2">
            Live list unavailable
          </Typography>
          <Button size="small" onClick={retry}>
            Retry
          </Button>
        </div>
      )}
      {apply && (
        <Button size="small" aria-label="Show updated list" onClick={apply}>
          Update
        </Button>
      )}
      {snapshot.rows.length > 0 &&
        (groups ? (
          <GroupedVirtuoso
            key="grouped"
            aria-labelledby={label}
            data-testid="saved-entity-list-scroller"
            ref={list}
            className={css.List}
            groupCounts={groups.map(({ count }) => count)}
            groupContent={(index) => (
              <DateHeading label={groups[index].label} />
            )}
            rangeChanged={onRangeChanged}
            itemContent={(index) => renderRow(index, snapshot.rows[index])}
          />
        ) : (
          <Virtuoso
            key="flat"
            aria-labelledby={label}
            data-testid="saved-entity-list-scroller"
            ref={list}
            className={css.List}
            data={snapshot.rows}
            rangeChanged={onRangeChanged}
            computeItemKey={(_, row) => row.id}
            itemContent={(index, row) => renderRow(index, row)}
          />
        ))}
    </>
  );
}
