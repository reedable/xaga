import { ListItemButton, ListItemText, Typography } from "@mui/material";
import { Button } from "../controls/Button";
import { GroupedVirtuoso, Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { useImperativeHandle, useMemo, useRef } from "react";
import colorCss from "../../colors.module.css";
import { CircleIcon } from "../icons/CircleIcon";
import statusCss from "../EntityStatus.module.css";
import cx from "../../utils/cx";
import formatDate from "../../utils/formatDate";
import { DateHeading } from "./DateHeading";
import { FirstRowSpace } from "./FirstRowSpace";
import { useLocalDay } from "../../hooks/useLocalDay";
import { groupByLocalDay, groupByListedDay, isDateOrdered } from "./dateGroups";
import Quotes from "../Quotes";
import { IMPORTED, TRASH } from "../../collections";
import { historyPeriodOf } from "../../readingHistory";
import css from "./EntityList.module.css";
import type { StartupView } from "./useRestoreStartupView";

type Row = StartupView["rows"][number];

export type RestoredListHandle = {
  /** The first row in view, how far to scroll past it, and the row with focus. */
  position: () => { id?: string; offset: number; focusedId?: string };
};

/** The rows that were displayed when Xaga last closed, until the live list replaces
 *  them. They look like the live list, so nothing here says that they were restored. */
export function RestoredList({
  ref,
  snapshot,
  emptyMessage,
  selectedId,
  leaving,
  onScrolling,
  retry,
  apply,
  onOpen,
}: {
  ref: React.Ref<RestoredListHandle>;
  snapshot: StartupView;
  /** Shown in place of the rows when there are none. */
  emptyMessage?: string;
  selectedId?: string;
  /** The rows that close because the live list lacks them. */
  leaving?: ReadonlySet<string>;
  onScrolling: (scrolling: boolean) => void;
  retry?: () => void;
  apply?: () => void;
  onOpen: (row: Row) => void;
}) {
  const list = useRef<VirtuosoHandle>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const scroller = useRef<HTMLElement | null>(null);
  const setScroller = (element: HTMLElement | Window | null) => {
    scroller.current = element instanceof HTMLElement ? element : null;
  };
  useImperativeHandle(
    ref,
    () => ({
      position: () => {
        const top = scroller.current?.getBoundingClientRect().top ?? 0;
        // The live list places its first row directly below the pinned heading.
        const heading =
          scroller.current?.querySelector("h3")?.getBoundingClientRect()
            .height ?? 0;
        const box = (id: string) =>
          nodes.current.get(id)?.getBoundingClientRect();
        const first = snapshot.rows.find(
          ({ id }) =>
            !leaving?.has(id) &&
            (box(id)?.bottom ?? -Infinity) > top + heading + 1
        );
        return {
          id: first?.id,
          offset: first ? top + heading - box(first.id)!.top : 0,
          focusedId: snapshot.rows.find(
            ({ id }) => nodes.current.get(id) === document.activeElement
          )?.id,
        };
      },
    }),
    [leaving, snapshot.rows]
  );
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
    <div className={cx(css.ListEntity, leaving?.has(row.id) && css.Leaving)}>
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
              {row.title}
            </Quotes>
          }
          secondary={
            <>
              <span className={statusCss.EntityStatus}>
                {row.unread && (
                  <CircleIcon filled className={statusCss.UnreadIcon} />
                )}
                <span className={statusCss.Byline}>
                  {[
                    row.date &&
                      formatDate({
                        id: row.id,
                        title: row.title,
                        createdAt: row.date,
                      }),
                    row.host,
                  ]
                    .filter(Boolean)
                    .join(" • ")}
                </span>
              </span>
              {row.trashed && <span className={css.TrashStatus}>In Trash</span>}
            </>
          }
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
      {retry && (
        <div className={css.RestoredListNotice}>
          <Typography role="status" variant="body2">
            Live list unavailable
          </Typography>
          <Button size="small" onClick={retry}>
            Retry
          </Button>
        </div>
      )}
      {apply && (
        <div className={css.RestoredListNotice}>
          <Button
            size="small"
            aria-label="Show latest articles"
            onClick={apply}
          >
            Show Latest Articles
          </Button>
        </div>
      )}
      {snapshot.rows.length === 0 && (
        <div className={cx(css.List, css.Placeholder)}>
          {emptyMessage && (
            <Typography component="div" variant="body2" color="text.disabled">
              {emptyMessage}
            </Typography>
          )}
        </div>
      )}
      {snapshot.rows.length > 0 &&
        (groups ? (
          <GroupedVirtuoso
            key="grouped"
            data-testid="restored-list-scroller"
            ref={list}
            className={css.List}
            groupCounts={groups.map(({ count }) => count)}
            groupContent={(index) => (
              <DateHeading label={groups[index].label} />
            )}
            scrollerRef={setScroller}
            isScrolling={onScrolling}
            itemContent={(index) => renderRow(index, snapshot.rows[index])}
          />
        ) : (
          <Virtuoso
            key="flat"
            data-testid="restored-list-scroller"
            ref={list}
            className={css.List}
            data={snapshot.rows}
            components={{ Header: FirstRowSpace }}
            scrollerRef={setScroller}
            isScrolling={onScrolling}
            computeItemKey={(_, row) => row.id}
            itemContent={(index, row) => renderRow(index, row)}
          />
        ))}
    </>
  );
}
