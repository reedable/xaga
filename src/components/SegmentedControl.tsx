import type { CSSProperties, KeyboardEvent } from "react";
import cx from "../utils/cx";
import css from "./SegmentedControl.module.css";

/**
 * A single choice among a few options, drawn as joined buttons of one width. The
 * choices are native radios, or tabs when each one shows a panel. Either way the
 * arrow keys move the choice, and a screen reader announces the group and each
 * choice.
 */
export default function SegmentedControl<T extends string>({
  name,
  label,
  labelledBy,
  testId,
  options,
  value,
  onChange,
  variant = "secondary",
  size = "standard",
  inline = false,
  disabled,
  tabs,
}: {
  /** The radios' shared name. Tabs need none. */
  name?: string;
  label?: string;
  /** The id of a visible label, instead of `label`. */
  labelledBy?: string;
  testId?: string;
  options: readonly { value: T; label: string; testId?: string }[];
  value: T;
  onChange: (value: T) => void;
  /** `primary` fills the chosen segment with the accent, `secondary` with gray. */
  variant?: "primary" | "secondary";
  /** `compact` is the height of a regular control, 1.5rem. */
  size?: "standard" | "compact";
  /** For a line of a form: only as wide as the choices, on a flat gray track. */
  inline?: boolean;
  disabled?: boolean;
  /** Makes the choices tabs, and names the tab and the panel of each. */
  tabs?: { tabId: (value: T) => string; panelId: (value: T) => string };
}) {
  function handleTabKeyDown(event: KeyboardEvent<HTMLElement>, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
      return;
    const last = options.length - 1;
    const next = {
      ArrowLeft: index ? index - 1 : last,
      ArrowRight: index < last ? index + 1 : 0,
      Home: 0,
      End: last,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const tabElements =
      event.currentTarget.parentElement?.querySelectorAll<HTMLElement>(
        '[role="tab"]'
      );
    tabElements?.[next].focus();
    onChange(options[next].value);
  }

  return (
    <div
      role={tabs ? "tablist" : "radiogroup"}
      aria-label={label}
      aria-labelledby={labelledBy}
      data-testid={testId}
      className={cx(
        css.Segments,
        variant === "primary" ? css.Primary : css.Secondary,
        size === "compact" && css.Compact,
        inline && css.Inline
      )}
      style={
        {
          "--segment-index": options.findIndex((o) => o.value === value),
          "--segment-count": options.length,
        } as CSSProperties
      }
    >
      {options.map((option, index) =>
        tabs ? (
          <button
            key={option.value}
            type="button"
            role="tab"
            id={tabs.tabId(option.value)}
            aria-controls={tabs.panelId(option.value)}
            aria-selected={value === option.value}
            tabIndex={value === option.value ? 0 : -1}
            disabled={disabled}
            data-testid={option.testId}
            className={css.Segment}
            onClick={() => onChange(option.value)}
            onKeyDown={(event) => handleTabKeyDown(event, index)}
          >
            <span>{option.label}</span>
          </button>
        ) : (
          <label key={option.value} className={css.Segment}>
            <input
              type="radio"
              name={name}
              value={option.value}
              disabled={disabled}
              data-testid={option.testId}
              checked={value === option.value}
              onChange={() => onChange(option.value)}
            />
            <span>{option.label}</span>
          </label>
        )
      )}
      {/* The labels again in the active color, showing only through the window
          that slides to the chosen segment. The text is drawn by CSS, so it is
          neither read out nor found twice. */}
      <div aria-hidden className={css.Active}>
        {options.map((option) => (
          <span key={option.value} data-label={option.label} />
        ))}
      </div>
    </div>
  );
}
