import { FilterList } from "@mui/icons-material";
import { Badge, IconButton, Tooltip } from "@mui/material";
import type { Ref } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { isLibraryFilterSet } from "../../libraryFilter";
import cx from "../../utils/cx";
import css from "./SidebarFilterControl.module.css";

/** Shows and hides the filter panel, and marks an active filter. */
export default function SidebarFilterControl({
  ref,
  className,
  nameFilter,
  open,
  panelId,
  onToggle,
}: {
  ref?: Ref<HTMLButtonElement>;
  className?: string;
  nameFilter: string;
  open: boolean;
  panelId: string;
  onToggle: () => void;
}) {
  const { filter, libraryFilter } = useCollectionFilter();
  const active =
    filter !== "all" ||
    !!nameFilter.trim() ||
    isLibraryFilterSet(libraryFilter);

  const label = active
    ? "Filter collections and items (filter active)"
    : "Filter collections and items";

  return (
    <Tooltip title={label} disableInteractive>
      <IconButton
        ref={ref}
        data-testid="sidebar-filter-trigger"
        className={cx(className, css.Trigger, open && css.Open)}
        size="small"
        aria-label={label}
        aria-controls={open ? panelId : undefined}
        aria-expanded={open}
        onClick={onToggle}
      >
        <Badge color="primary" variant="dot" invisible={!active}>
          <FilterList fontSize="small" />
        </Badge>
      </IconButton>
    </Tooltip>
  );
}
