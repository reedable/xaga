import { windowDragHandlers } from "../../utils/windowDrag";
import css from "./TitleBar.module.css";

interface TitleBarProps {
  className?: string;
}

export function TitleBar({ className }: TitleBarProps) {
  const classes = [css.TitleBar, className].filter(Boolean).join(" ");

  return (
    <div className={classes} {...windowDragHandlers}>
      <div
        className={css.TrafficLightSpacer}
        data-testid="traffic-light-spacer"
      />
    </div>
  );
}
