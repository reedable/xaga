import { Collapse, List, Menu, MenuItem, Typography } from "@mui/material";
import { RightChevron } from "../icons/Chevrons";
import { ToggleButton } from "../controls/ToggleButton";
import {
  Children,
  isValidElement,
  useContext,
  useMemo,
  useRef,
  useState,
  type HTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { Virtuoso, type ItemProps, type VirtuosoHandle } from "react-virtuoso";
import { CollectionFilterContext } from "../../providers/CollectionFilterContext";
import cx from "../../utils/cx";
import { formatCount } from "../../utils/collectionCounts";
import css from "./ExpandableList.module.css";
import type { AddAction } from "./SidebarAddControl";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useRowContextMenu, type RowContextMenu } from "./useRowContextMenu";
import { useRowRearrangement } from "./useRowRearrangement";
import { SidebarListLayoutContext } from "./SidebarListLayoutContext";

// Keep the measured wrapper as the list item; row content can contain multiple controls.
function VirtualItem({
  item: _item,
  context,
  ...props
}: ItemProps<ReactNode> & { context?: { itemCount: number } }) {
  return (
    <div
      {...props}
      role="listitem"
      aria-posinset={props["data-index"] + 1}
      aria-setsize={context?.itemCount}
    />
  );
}

const virtualComponents = { Item: VirtualItem };

const rowKey = (index: number, row: ReactNode) =>
  isValidElement(row) ? (row.key ?? index) : index;

function focusableControls(row: Element) {
  return [
    ...row.querySelectorAll<HTMLElement>(
      "button, a[href], input, select, textarea, [tabindex]"
    ),
  ].filter(
    (control) =>
      control.tabIndex >= 0 &&
      !control.matches(":disabled") &&
      control.getClientRects().length > 0
  );
}

/** The context menu of a section header. */
function HeaderMenu({
  actions,
  menu,
}: {
  actions: AddAction[];
  menu: RowContextMenu;
}) {
  const readOnly = useLibraryReadOnly();
  return (
    <Menu {...menu.menuProps} transitionDuration={0}>
      {actions.map(({ testId, label, run }) => (
        <MenuItem
          key={testId}
          data-testid={testId}
          disabled={readOnly}
          onClick={() => {
            // The dialog returns focus to whatever holds it as it opens.
            menu.close();
            run();
          }}
        >
          {label}
        </MenuItem>
      ))}
    </Menu>
  );
}

/** Lets a section's header receive drags, and marks it while it does. */
export type HeaderDropTarget = Pick<
  HTMLAttributes<HTMLDivElement>,
  "className" | "onDragEnter" | "onDragLeave" | "onDragOver" | "onDrop"
>;

export interface ExpandableListProps {
  children?: ReactNode;
  className?: string;
  count: number;
  label: string;
  section?: string;
  /** Nested trees manage their own rendering and can opt out. */
  virtualized?: boolean;
  isExpanded: boolean;
  onClickHeader: () => void;
  /** What the header's context menu offers. Without any, no menu opens. */
  addActions?: AddAction[];
  headerDropTarget?: HeaderDropTarget;
}

export default function ExpandableList({
  children,
  className,
  count,
  label,
  section,
  virtualized = true,
  isExpanded,
  onClickHeader,
  addActions = [],
  headerDropTarget,
}: ExpandableListProps) {
  const layout = useContext(SidebarListLayoutContext);
  const compact = layout?.compact ?? false;
  const filtering = useContext(CollectionFilterContext)?.libraryFiltering;
  const headerMenu = useRowContextMenu();
  const [scrollParent, setScrollParent] = useState<HTMLDivElement | null>(null);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const rows = useMemo(() => Children.toArray(children), [children]);
  const order = useMemo(
    () => JSON.stringify(rows.map((row, index) => rowKey(index, row))),
    [rows]
  );
  useRowRearrangement(scrollParent, order, virtualized && isExpanded);
  const virtualContext = useMemo(
    () => ({ itemCount: rows.length }),
    [rows.length]
  );

  function handleKeyDown(event: KeyboardEvent<HTMLElement>) {
    if (
      !virtualized ||
      event.key !== "Tab" ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey
    )
      return;
    const target = event.target as HTMLElement;
    const row = target.closest<HTMLElement>("[data-item-index]");
    if (!row) return;
    const controls = focusableControls(row);
    const boundary = event.shiftKey ? controls[0] : controls.at(-1);
    if (target !== boundary) return;

    const direction = event.shiftKey ? -1 : 1;
    let index = Number(row.dataset.itemIndex) + direction;
    // Loading/status rows have no controls and must not interrupt Tab traversal.
    while (index >= 0 && index < rows.length) {
      const next = scrollParent?.querySelector(`[data-item-index="${index}"]`);
      if (!next || focusableControls(next).length > 0) break;
      index += direction;
    }
    if (index < 0 || index >= rows.length) return;

    event.preventDefault();
    virtuosoRef.current?.scrollIntoView({
      index,
      behavior: "auto",
      done: () => {
        const next = scrollParent?.querySelector(
          `[data-item-index="${index}"]`
        );
        if (!next) return;
        const nextControls = focusableControls(next);
        (event.shiftKey ? nextControls.at(-1) : nextControls[0])?.focus();
      },
    });
  }
  return (
    <>
      <div
        {...(addActions.length
          ? headerMenu.bind(undefined)
          : { onContextMenu: (event) => event.preventDefault() })}
        {...headerDropTarget}
        data-sidebar-section-header={section}
        data-section-label={label}
        inert={compact}
        aria-hidden={compact || undefined}
        className={cx(
          className,
          css.ExpandableListHeaderWrapper,
          headerDropTarget?.className,
          compact && css.MeasurementHeader
        )}
      >
        <ToggleButton
          data-testid={section && `sidebar-${section}-toggle`}
          className={css.ExpandableListHeader}
          selected={isExpanded}
          value="checked"
          onClick={onClickHeader}
        >
          <Typography className={css.Label} component="div" variant="overline">
            {label}
          </Typography>{" "}
          {/* The number of matches takes the chevron's place while filtering. */}
          <span className={cx(css.State, filtering && css.Counted)}>
            {filtering && (
              <span
                data-section-count={count}
                data-matching={count > 0 || undefined}
                className={cx(css.Count, count > 0 && css.Matching)}
              >
                {formatCount(count)}
              </span>
            )}
            <RightChevron className={css.ChevronIcon} />
          </span>
        </ToggleButton>
      </div>

      {addActions.length > 0 && (
        <HeaderMenu actions={addActions} menu={headerMenu} />
      )}

      <div
        ref={setScrollParent}
        // Keep outgoing rows out of input and accessibility queries while Collapse animates.
        inert={!isExpanded}
        aria-hidden={!isExpanded}
        className={cx(
          className,
          css.ExpanderContent,
          isExpanded && css.Expanded
        )}
      >
        <Collapse in={isExpanded} timeout={0}>
          <List
            component={virtualized ? "div" : "ul"}
            role="list"
            onKeyDown={handleKeyDown}
            data-testid={section && `sidebar-${section}-list`}
            aria-label={label}
            dense
            disablePadding
          >
            {!virtualized
              ? children
              : scrollParent &&
                rows.length > 0 && (
                  <Virtuoso
                    ref={virtuosoRef}
                    components={virtualComponents}
                    context={virtualContext}
                    customScrollParent={scrollParent}
                    data={rows}
                    computeItemKey={rowKey}
                    itemContent={(_index, row) => row}
                    increaseViewportBy={100}
                  />
                )}
          </List>
        </Collapse>
      </div>
    </>
  );
}
