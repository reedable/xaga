import type { HTMLAttributes } from "react";
import css from "./EntityList.module.css";

/**
 * A pinned date heading. It is plain text in reading order, not a tab stop,
 * so keyboard navigation moves between rows only. One with a context menu can
 * take focus back when the menu closes.
 */
export function DateHeading({
  label,
  contextMenu,
}: {
  label: string;
  contextMenu?: HTMLAttributes<HTMLElement>;
}) {
  return (
    <h3
      className={css.DateHeading}
      tabIndex={contextMenu?.onKeyDown ? -1 : undefined}
      {...contextMenu}
    >
      {label}
    </h3>
  );
}
