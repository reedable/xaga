import type { CSSProperties } from "react";
import css from "./SegmentedControl.module.css";

/** A single choice among a few options, drawn like the theme's Tabs. */
export default function SegmentedControl<T extends string>({
  name,
  label,
  options,
  value,
  onChange,
}: {
  name: string;
  label: string;
  options: readonly { value: T; label: string; testId?: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={css.Segments}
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
