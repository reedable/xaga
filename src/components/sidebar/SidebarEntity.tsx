import { RssFeed } from "@mui/icons-material";
import {
  CircularProgress,
  ListItem,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  type ListItemProps,
} from "@mui/material";
import { motion, useReducedMotion } from "framer-motion";
import { forwardRef, type ElementType, type ReactNode } from "react";
import cx from "../../utils/cx";
import css from "./SidebarEntity.module.css";
import HighlightedName from "./HighlightedName";

const MotionListItem = motion(ListItem);
const DivListItem = forwardRef<HTMLDivElement, ListItemProps<"div">>(
  function DivListItem(props, ref) {
    return <ListItem {...props} component="div" ref={ref} />;
  }
);

type SidebarSummary = {
  title: string;
  entryCount: number;
  unreadCount: number;
};

export interface SidebarEntityProps<T extends SidebarSummary> {
  component?: "li" | "div";
  className?: string;
  testId?: string;
  collection: T;
  icon?: ElementType;
  loading?: boolean;
  /** Progress shown beneath the title, such as a pending rename. */
  status?: string;
  selected?: boolean;
  onSelectCollection: (collection: T) => void;
  renderSecondaryAction?: (collection: T) => ReactNode;
}

export default function SidebarEntity<T extends SidebarSummary>({
  component = "li",
  className,
  testId,
  collection,
  icon: Icon = RssFeed,
  loading = false,
  status,
  selected = false,
  onSelectCollection,
  renderSecondaryAction,
}: SidebarEntityProps<T>) {
  // Virtuoso owns virtual row geometry; layout transforms would compete with it.
  const Row = component === "li" ? MotionListItem : DivListItem;
  // Rows move to their new place at once when the user prefers reduced motion.
  const reducedMotion = useReducedMotion();
  return (
    <Row
      {...(component === "li" && !reducedMotion
        ? {
            layout: true,
            transition: { duration: 0.3, ease: "easeOut" as const },
          }
        : {})}
      disablePadding
      secondaryAction={renderSecondaryAction?.(collection)}
    >
      <ListItemButton
        data-testid={testId}
        className={cx(className)}
        selected={selected}
        aria-current={selected || undefined}
        onClick={() => onSelectCollection(collection)}
      >
        <ListItemIcon className={css.ListItemIcon}>
          {loading ? (
            <CircularProgress size={16} />
          ) : (
            <Icon className={css.Icon} />
          )}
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
