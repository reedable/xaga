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
- `compact` sets the regular control size, `1.5rem` tall with `0.8125rem` text.
  The default is the larger field used by form dropdowns.
- `label` shows a visible label above the field and names the control, so a
  labeled dropdown needs no `aria-label`. Otherwise pass `aria-label` or
  `SelectDisplayProps`. Keep `role="combobox"` and `data-testid` where tests
  rely on them.
- Extend `Dropdown` when a use needs more than it supports. Do not restyle it
  at the call site.

`Autocomplete` fields are text-filtered comboboxes, not dropdowns, and are
outside this rule.

## Buttons

Every button comes from `src/components/controls`: `Button`, `IconButton`,
`ToggleButton` and `ToggleButtonGroup`, and `SwatchButton` for round color
swatches. The `local/shared-button-controls` lint rule rejects importing MUI's
button components anywhere else, so a fix to a button reaches all of them.
`src/theme/appTheme.ts` defines button size and shape for every `Button`,
`ToggleButton`, and `IconButton`. Choose a size with the `size` prop; do not
restate a button's height, width, padding, or font size in a component or CSS
module.

- `Button` and `ToggleButton` text sizes match the macOS 27 push-button control
  sizes small, regular, and large: heights of `1.25rem`, `1.5rem`, and
  `1.75rem`, with `0.8125rem` text from regular up.
- `IconButton` is square at `1.5rem` (`small`), `1.75rem` (`medium`), and
  `2rem` (`large`). Toolbar buttons use `large`.
- A `Button` behaves as a macOS push button. It has a raised bezel and no
  ripple, hover change, or bold text. It darkens while pressed and shows a
  translucent accent ring when the keyboard focuses it. The `contained` variant
  is the default button and takes the accent fill; use it for the one action
  that Return triggers. A disabled button is dimmed.
- A button whose action permanently deletes data uses `color="error"`. The theme
  takes `error` from the `--destructive` color in `src/index.css`, so every
  destructive control shares one red in light and dark appearance.
- The sidebar section header is a `ToggleButton` styled as a list row; it keeps
  its own size.
