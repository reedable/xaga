import { ButtonBase } from "@mui/material";
import type { ComponentType } from "react";
import css from "./ToolbarTabs.module.css";

export interface ToolbarTab {
  id: string;
  label: string;
  Icon: ComponentType<{ className?: string }>;
  testId?: string;
}

/** The icon tabs across the top of a macOS settings window. Each shows one
 *  pane, and the window takes the pane's name as its title. */
export function ToolbarTabs({
  label,
  tabs,
  selected,
  onSelect,
}: {
  label: string;
  tabs: ToolbarTab[];
  selected?: string;
  onSelect: (id: string) => void;
}) {
  return (
    <nav aria-label={label} className={css.Tabs}>
      {tabs.map(({ id, label, Icon, testId }) => (
        <ButtonBase
          key={id}
          className={css.Tab}
          data-testid={testId}
          aria-current={id === selected ? "page" : undefined}
          onClick={() => onSelect(id)}
        >
          <Icon className={css.Icon} />
          {label}
        </ButtonBase>
      ))}
    </nav>
  );
}
