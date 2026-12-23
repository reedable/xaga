import type { CSSProperties } from "react";
import cx from "../utils/cx";
import css from "./SegmentedControl.module.css";

/** A single choice among a few options, drawn like the theme's Tabs. */
export default function SegmentedControl<T extends string>({
  name,
  label,
  options,
  value,
  onChange,
  variant,
}: {
  name: string;
  label: string;
  options: readonly { value: T; label: string; testId?: string }[];
  value: T;
  onChange: (value: T) => void;
  /** `compact` is the height of a regular control, 1.5rem. */
  variant?: "compact";
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={cx(css.Segments, variant === "compact" && css.Compact)}
      style={
        {
          "--segment-index": options.findIndex((o) => o.value === value),
          "--segment-count": options.length,
        } as CSSProperties
      }
    >
      {options.map((option) => (
        <label key={option.value} className={css.Segment}>
          <input
            type="radio"
            name={name}
            data-testid={option.testId}
            checked={value === option.value}
            onChange={() => onChange(option.value)}
          />
          <span>{option.label}</span>
        </label>
      ))}
    </div>
  );
}
