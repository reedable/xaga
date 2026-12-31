# Xaga UI styling

Xaga UI lengths use multiples of `0.0625rem` (one sixteenth of a rem).
Write values in decimal notation, such as `0.125rem`, `1.25rem`, or
`-0.0625rem`. Zero may be unitless.

## Color palette

`src/palette/` holds the colors and spacing as CSS cascade layers. `index.css` is the
only file that declares the layers and their order. Both the main window and the
generated article document load it.

1. `macos.css` holds the macOS colors, unmodified. It is always on and defines
   every variable in the palette.
2. `xaga.css` holds Xaga's overrides of macOS colors, for accessibility. It is empty
   until the macOS styling is settled.

Use the variables without checking which layer is on. To add a color, define it
in `macos.css` first. To change one for accessibility, override it in `xaga.css`
and record both contrast ratios beside it.

The `data-palette` attribute on `<html>` lists the enabled layers. **Improve
color contrast** in Appearance settings turns `xaga` off and on. It is on by
default. `src/palette/layers.ts` defines the attribute's value, and
`src-tauri/src/theme.rs` sets it before the page loads. An optional layer added
later needs a name in both.

Use the variable whose role matches the surface rather than repeating its value:

- `--system-window-background` for the background of a window or a dialog that
  stands in for one, such as the feed refresh failures dialog.
- `--system-control-background` for a large interface element, such as a list.
  `--surface-content` takes its value from it.
- `--system-text-background` for the background behind text, such as the article.
  With increased contrast, the article keeps lliwio's background instead.
- `--system-under-page-background` for the area behind a document's content.
- `--system-titlebar-background` for the toolbar strip across the top of the list and
  reading panes and the Settings window, and `--system-sidebar-background` for the Sidebar. In dark
  appearance both are lighter than the content, as in Mail.
- `--system-sidebar-selection` for the selected Sidebar row.
- `--system-alert-background` for a dialog that asks the user to confirm or choose.
  Use `AlertDialog` for these. Use `Sheet` for a form or a list; it takes the
  window background, as a macOS sheet does. Notifications use this color too.
- `--system-field` for text fields.
- `--system-control` for the fill of a push button, dropdown, or stepper, and the
  track of a segmented control in a form.
- `--system-toolbar-control` for toolbar capsules, round toolbar buttons, the track
  of a segmented control outside a form, and the controls of the Sidebar's filter panel.
- `--system-control-off` for the track of a switch that is off, a toolbar button that
  is on, and the chosen segment of a `secondary` segmented control.
- `--system-control-destructive` for the fill of a button that deletes data, with
  `--on-destructive` for its text. Use `--destructive` for red text elsewhere,
  and `--warning` for a warning icon.
- `--control-accent` for the fill of a default button, the chosen segment of a
  `primary` segmented control, a
  switch that is on, or the highlighted item in a menu, with `--on-accent` for text and icons on it.
- `--link` for link text.
- `--focus-ring` for every keyboard focus ring.
- `--text-primary`, `--text-secondary`, and `--text-disabled` for text.
- `--swatch-*` for bookmark and highlight swatches.

`src/index.css` defines Xaga's own surfaces, such as the sidebar and toolbar
capsules, which have no macOS color that CSS can use.

Use `SegmentedControl` for every segmented control. It is a radio group, or tabs when
each choice shows a panel, and it slides the fill under the labels.

- `variant` sets the fill of the chosen segment: gray for `secondary`, the default, as
  in Calendar's toolbar, or the accent for `primary`. The Sidebar's collection filter
  and the choices in a form are `primary`.
- `size` is `standard` or `compact`, the `1.5rem` height of a regular control.
- `inline` fits the control in a line of a form: it is only as wide as its choices, and
  its track is flat and gray like the other form controls.

`src-tauri/src/theme.rs` repeats the window background because it paints the
window before any stylesheet loads. Change both together.

## Spacing

Spacing comes from the same layers as color. `macos.css` defines the `--space-*`
variables from measurements of macOS 27, and `xaga.css` can override them. Use
the variable that says how two things relate, not the one with the right size:

- `--space-related` between parts of one thing, such as a label and its control,
  a field and the line that qualifies it, or two buttons.
- `--space-row` between the rows of a form.
- `--space-group` where one group ends and the next begins.
- `--space-inset` between the edge of a sheet or pane and its content.
- `--space-title` between a sheet's title and its content.
- `--space-chip` around the chips in a field.
- `--space-alert-*` in alerts and `--space-settings-*` in Settings groups.

Padding inside a control, such as a button, belongs to the control's size and is
not part of this scale.

## Text fields

`src/theme/appTheme.ts` styles every outlined `TextField` after Mail on macOS 27.
Do not restyle one at the call site.

- In a dialog, a `FormRow` labels the field. Elsewhere a label stands above its
  field in regular weight, and does not float.
- The placeholder is an example of a valid value, in the secondary text color.
- Focus draws the accent ring around the field.
- A field that can be cleared shows the round Clear button once it has text.

## Settings

The window follows Mail's settings on macOS 27: `ToolbarTabs` across the top
choose a pane, and the window takes the pane's name as its title. A pane does not
repeat its name as a heading.

The panes follow System Settings. Put related settings in a `SettingsGroup`, one
`SettingsRow` each, with the name and any description at the leading edge and the
control at the trailing edge. A dropdown in a row takes `inline`.

- A setting that is on or off and has its own row is a switch: use
  `SettingsSwitch`.
- A `Checkbox` is for choosing several items from a list, for an option that
  belongs to another setting, and for options in a dialog.
- A choice among values is a dropdown. Two or three short values can be radio
  buttons in the row instead, as System Settings does for the menu bar size.

## Dialogs

`src/theme/appTheme.ts` lays out every dialog after Mail on macOS 27. Do not
restyle a title, padding, or button at the call site.

A dialog states what it is for, and that decides its width. It never sets its own
width, however much or little it contains.

| Kind           | Component                | For                                         |
| -------------- | ------------------------ | ------------------------------------------- |
| Prompt         | `<Sheet kind="prompt">`  | One question that finishes an action        |
| Editor         | `<Sheet kind="editor">`  | Setting up or changing an item              |
| Report         | `<Sheet kind="report">`  | A list or details to read                   |
| Alert          | `<AlertDialog>`          | A decision, or a message to acknowledge     |
| Detailed alert | `<AlertDialog detailed>` | The same, when the message needs explaining |

`macos.css` defines a `--width-*` variable for each kind, and `xaga.css` can
override them one at a time.

A sheet has a large centered title in title case, and a rule above the buttons.

- Put the fields in a `DialogForm`, one `FormRow` each. The label stands at the
  leading side of its control, and every control takes the regular size.
- Give `startsGroup` to a row where the subject changes, and around a row with
  more than one line of controls. Even spacing hides which controls belong
  together.
- `FavoriteDestination` is always the last row. The rows above it describe the
  item, and it only says where the item appears in Favorites.
- Cancel comes first and the primary action last, both at the trailing edge. A
  Delete button stands at the leading edge (`mr: "auto"`).
- Do not add a close button to the title or a `Divider` above the buttons.

A dialog that only tells the user something or asks a question is an
`AlertDialog`. It is narrow, with a short title and one primary or destructive
action. See [Destructive actions](destructive_actions.md) for one that confirms a
deletion. As in macOS, a title that is a complete sentence or a question takes
sentence case and ending punctuation, such as “Library cannot open.” A title that
is a fragment takes title case without ending punctuation, such as “Favorite
Unavailable”.

- List the buttons with Cancel first and the main action last. Two share a line
  when both fit; otherwise they stack with the last on top.

## Notifications

`Alert` (`src/components/controls/Alert.tsx`) shows a message within a view. Only
its icon has the color of the severity. Set `notification` on an `Alert` in a
`Snackbar` to draw it as a macOS notification: a neutral raised panel at the
`--width-notification` width. An error sits at the bottom of the window, and
moves to the top while a dialog is open so that it stays clear of the dialog's
buttons. It is hidden while its own details are open.

Background progress is not a notification. `SidebarProgress` shows it as quiet text at
the bottom of the Sidebar: a rebuild of the index, the setup of the search model, or
**Updating…**. A message that reports a problem or offers an action stays a notification.

## Dropdowns

`Dropdown` (`src/components/Dropdown.tsx`) is the only dropdown in the app. It
wraps a MUI `Select` with macOS pop-up chevrons. No
component builds its own `Select`, `NativeSelect`, or `TextField select`.

- Style it in `Dropdown.tsx`, `Dropdown.module.css`, and `CapsuleField.module.css`.
  A call site sets only placement and size through `className`.
- It accepts the `Select` props except `variant` and `size`. Use `multiple` for
  several choices, `native` with `<option>` children for a native menu, and
  `displayEmpty` for an empty value that has its own item.
- The default is the regular control size, `1.5rem` tall with `0.8125rem` text.
  `large` is the taller capsule that chooses the collection a pane shows.
- A checkmark marks each current choice in the menu, including with `multiple`.
  Do not add checkboxes to the options.
- `label` shows a visible label above the field and names the control, so a
  labeled dropdown needs no `aria-label`. Otherwise pass `aria-label` or
  `SelectDisplayProps`. Keep `role="combobox"` and `data-testid` where tests
  rely on them.
- Extend `Dropdown` when a use needs more than it supports. Do not restyle it
  at the call site.

`Autocomplete` fields are text-filtered comboboxes, not dropdowns, and are
outside this rule.

## Icons

The icons Xaga draws are in `src/components/icons`. Each one draws inside
`Icon`, which does not depend on MUI.

- Draw an outline symbol inside `Outline`, which sets the line shared by the
  toolbar icons.
- Draw a symbol once. If two icons share a shape, build both from it.
- An icon is as large as its font size and has the color of the text around it.
  Set the size with `small` or a class at the call site. A new size does not
  need a new icon.
- An icon's line is as heavy as the text around it. Set `font-weight` on the
  element that holds both the icon and its label, not on the label alone. The
  build repeats each `font-weight` as `--font-weight`, and `Icon.module.css` sets
  every line from it. Write the weight as `font-weight`, not in a `font`
  shorthand. The icon of a selected Sidebar row is heavier than its title, because
  the difference hardly shows at that size.
- A part that would blur when heavier, such as the slats of the trash can, sets
  its own `strokeWidth`.
- `Icon` is hidden from assistive technology. Name the control that holds it.

## Selected rows

The text of a selected row in the Sidebar or the ListView is heavier, so that selection
does not rely on color alone. Selecting a row must not move anything in it, so the width
of its text must not change. Set `font-variation-settings: "GRAD" 600`, the grade of the
macOS system font, which makes letters heavier without making them wider. Do not set
`font-weight`. The grade does not reach an icon's line, so set `--font-weight` for an icon
that gets heavier with its row.

## Buttons

Every button comes from `src/components/controls`: `Button`, `IconButton`,
`ToggleButton`, and `SwatchButton` for round color
swatches. The `local/shared-button-controls` lint rule rejects importing MUI's
button components anywhere else, so a fix to a button reaches all of them.
`src/theme/appTheme.ts` defines button size and shape for every `Button`,
`ToggleButton`, and `IconButton`. Choose a size with the `size` prop; do not
restate a button's height, width, padding, or font size in a component or CSS
module.

- `Button` and `ToggleButton` text sizes match the macOS 27 push-button control
  sizes small, regular, and large: heights of `1.25rem`, `1.5rem`, and
  `1.75rem`, with `0.8125rem` text from regular up.
- `RefreshButton` is an `IconButton` whose icon turns while something refreshes.
  See [motion](motion.md).
- `IconButton` is square at `1.5rem` (`small`), `1.75rem` (`medium`), and
  `2.25rem` (`large`). Toolbar buttons use `large`, which is `--toolbar-control-size`.
- Small and regular buttons are rounded rectangles and large ones are capsules,
  as in macOS 27. Set `capsule` to round the ends of a small or regular
  `Button` that is inside a capsule or beside chips, such as Restore in the
  address bar. Do not set a button's radius at the call site.
- A button has a flat fill, which does not change under the pointer, and no ripple or
  bold text. A `plain` icon button shows a light gray fill under the pointer. A button darkens
  while pressed, turns neutral while disabled, and shows an accent ring when the keyboard
  focuses it. Buttons and dropdowns have an outline only with increased contrast.

`Button` and `IconButton` are one component. Its `variant` says what the button
means, following the roles in Apple's Human Interface Guidelines:

| Variant       | Look                   | Use                                                                                        |
| ------------- | ---------------------- | ------------------------------------------------------------------------------------------ |
| `normal`      | Neutral fill           | Any action, including Cancel. The default for a labeled button.                            |
| `primary`     | Accent fill            | The likeliest action, which Return triggers. One per view, and never a destructive action. |
| `destructive` | Red text on a red tint | An action that permanently deletes data, except in an alert that confirms it.              |
| `toolbar`     | Raised round fill      | A button that stands alone in a toolbar.                                                   |
| `plain`       | No fill                | An icon inside a field, a row, or a toolbar capsule. The default for an icon-only button.  |
| `link`        | Accent text, no fill   | An inline action such as "Learn more".                                                     |

Set `selected` while a button's panel or option is on; it fills with gray, as in
Calendar.

The fill of a `large` `plain` icon button is set in `0.25rem` from the button's edge, as
in Finder, whether it is under the pointer, `selected`, or shows a bookmark color. These
are the buttons in toolbar capsules and in the title bar of the article's drawer.
`src/theme/appTheme.ts` sets the inset. The button keeps its full size and hit area.

`src/theme/buttonVariants.ts` defines the look of each variant.

- The sidebar section header is a `ToggleButton` styled as a list row; it keeps
  its own size, and draws its focus ring inside its edges because it fills the
  Sidebar's width.
