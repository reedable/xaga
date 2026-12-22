import { FilterList } from "@mui/icons-material";
import { Badge } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import type { Ref } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { isLibraryFilterSet } from "../../libraryFilter";
import cx from "../../utils/cx";
import css from "./SidebarFilterControl.module.css";

/** Shows and hides the filter panel. While the panel is closed, a dot marks an
 *  active filter; the open panel shows the filter itself. */
export default function SidebarFilterControl({
  ref,
  className,
  open,
  panelId,
  onToggle,
}: {
  ref?: Ref<HTMLButtonElement>;
  className?: string;
  open: boolean;
  panelId: string;
  onToggle: () => void;
}) {
  const { filter, libraryFilter } = useCollectionFilter();
  const active = filter !== "all" || isLibraryFilterSet(libraryFilter);

  const label = active
    ? "Filter collections and items (filter active)"
    : "Filter collections and items";

  return (
    <IconButton
      title={label}
      ref={ref}
      data-testid="sidebar-filter-trigger"
      className={cx(className, css.Trigger, open && css.Open)}
      size="large"
      aria-label={label}
      aria-controls={open ? panelId : undefined}
      aria-expanded={open}
      onClick={onToggle}
    >
      <Badge color="primary" variant="dot" invisible={!active || open}>
        <FilterList fontSize="small" />
      </Badge>
    </IconButton>
  );
}
