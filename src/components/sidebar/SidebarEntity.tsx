import {
  ListItem,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  type ListItemProps,
} from "@mui/material";
import { motion } from "framer-motion";
import { forwardRef, type ElementType, type ReactNode } from "react";
import { isEntry } from "../../types";
import cx from "../../utils/cx";
import { useHideSidebarOnIos } from "./useHideSidebarOnIos";
import { useRowMotion } from "./useRowMotion";
import css from "./SidebarEntity.module.css";
import HighlightedName from "./HighlightedName";

const MotionListItem = motion(ListItem);
const DivListItem = forwardRef<HTMLDivElement, ListItemProps<"div">>(
  function DivListItem(props, ref) {
    return <ListItem {...props} component="div" ref={ref} />;
  }
);

export interface SidebarEntityProps<T extends { title: string }> {
  component?: "li" | "div";
  className?: string;
  testId?: string;
  collection: T;
  icon: ElementType;
  /** Progress shown beneath the title, such as a pending rename. */
  status?: string;
  selected?: boolean;
  onSelectCollection: (collection: T) => void;
  renderSecondaryAction?: (collection: T) => ReactNode;
}

export default function SidebarEntity<T extends { title: string }>({
  component = "li",
  className,
  testId,
  collection,
  icon: Icon,
  status,
  selected = false,
  onSelectCollection,
  renderSecondaryAction,
}: SidebarEntityProps<T>) {
  // Virtuoso owns virtual row geometry; layout transforms would compete with it.
  // useRowRearrangement animates those rows instead.
  const Row = component === "li" ? MotionListItem : DivListItem;
  const rowMotion = useRowMotion();
  const hideSidebar = useHideSidebarOnIos();
  return (
    <Row
      {...(component === "li" ? rowMotion : {})}
      disablePadding
      secondaryAction={renderSecondaryAction?.(collection)}
    >
      <ListItemButton
        data-testid={testId}
        className={cx(className)}
        selected={selected}
        aria-current={selected || undefined}
        onClick={() => {
          onSelectCollection(collection);
          hideSidebar();
        }}
      >
        <ListItemIcon className={css.ListItemIcon}>
          <Icon
            className={cx(
              css.Icon,
              selected && css.Selected,
              selected && !isEntry(collection) && css.SelectedCollection
            )}
          />
        </ListItemIcon>

        <ListItemText
          primary={<HighlightedName name={collection.title} />}
          secondary={status}
          slotProps={{
            primary: {
              className: css.ListItemTextPrimary,
            },
          }}
        />
      </ListItemButton>
    </Row>
  );
}
