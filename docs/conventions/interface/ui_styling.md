# Xaga UI styling

Xaga UI lengths use multiples of `0.0625rem` (one sixteenth of a rem).
Write values in decimal notation, such as `0.125rem`, `1.25rem`, or
`-0.0625rem`. Zero may be unitless.

## Buttons

`src/theme/appTheme.ts` defines button size and shape for every MUI `Button`.
Its `small`, `medium`, and `large` sizes match the macOS 27 push-button
control sizes small, regular, and large: heights of `1.25rem`, `1.5rem`, and
`1.75rem`, with `0.8125rem` text from regular up. Choose a size with the
`size` prop. Do not restate a button's height, padding, or font size in a
component or CSS module. `IconButton` and `ToggleButton` are outside this
theme entry; their toolbar styling lives in `ToolbarControls`.
