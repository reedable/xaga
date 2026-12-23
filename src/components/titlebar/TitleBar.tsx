import { useWindowDrag } from "../../hooks/useWindowDrag";
import css from "./TitleBar.module.css";

interface TitleBarProps {
  className?: string;
}

export function TitleBar({ className }: TitleBarProps) {
  const drag = useWindowDrag();

  const classes = [css.TitleBar, className].filter(Boolean).join(" ");

  return (
    <div className={classes} {...drag}>
      <div
        className={css.TrafficLightSpacer}
        data-testid="traffic-light-spacer"
      />
    </div>
  );
}
