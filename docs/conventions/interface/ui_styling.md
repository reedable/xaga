# Xaga UI styling

Xaga UI lengths use multiples of `0.0625rem` (one sixteenth of a rem).
Write values in decimal notation, such as `0.125rem`, `1.25rem`, or
`-0.0625rem`. Zero may be unitless.

## Dropdowns

`Dropdown` (`src/components/Dropdown.tsx`) is the only dropdown in the app. It
wraps a MUI `Select` in the capsule style with macOS pop-up chevrons. No
component builds its own `Select`, `NativeSelect`, or `TextField select`.

- Style it in `Dropdown.tsx`, `Dropdown.module.css`, and `CapsuleField.module.css`.
  A call site sets only placement and size through `className`.
- It accepts the `Select` props except `variant` and `size`. Use `multiple` for
  several choices, `native` with `<option>` children for a native menu, and
  `displayEmpty` for an empty value that has its own item.
- `label` shows a visible label above the field and names the control, so a
  labeled dropdown needs no `aria-label`. Otherwise pass `aria-label` or
  `SelectDisplayProps`. Keep `role="combobox"` and `data-testid` where tests
  rely on them.
- Extend `Dropdown` when a use needs more than it supports. Do not restyle it
  at the call site.

`Autocomplete` fields are text-filtered comboboxes, not dropdowns, and are
outside this rule.
