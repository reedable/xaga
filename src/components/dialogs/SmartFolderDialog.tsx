import {
  Alert,
  Autocomplete,
  Box,
  Chip,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  TextField,
  useMediaQuery,
} from "@mui/material";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { DialogForm, FormHelp, FormRow } from "../controls/DialogForm";
import { SwatchButton } from "../controls/SwatchButton";
import { useContext, useState } from "react";
import { COLOR_NAMES } from "../../colors";
import colorCss from "../../colors.module.css";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { usePins } from "../../providers/PinsContext";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import TopicsContext from "../../providers/TopicsContext";
import {
  EMPTY_CRITERIA,
  missingCriteria,
  type SmartFolder,
  type SmartFolderCriteria,
  type SmartFolderMatch,
} from "../../smartFolders";
import {
  TAG_NAME_INPUT,
  sortTagsByName,
  tagNameComparison,
} from "../../utils/tags";
import { PopUpChevrons } from "../Dropdown";
import ShortcutDestination, {
  useShortcutSelection,
} from "./ShortcutDestination";
import css from "./SmartFolderDialog.module.css";

export default function SmartFolderDialog() {
  const { editing } = useSmartFolders();
  return editing === undefined ? null : (
    <SmartFolderForm key={editing?.id ?? "new"} folder={editing} />
  );
}

type Option = { id: string; title: string };

const colorTitle = (color: string) => color[0].toUpperCase() + color.slice(1);

/** The color criterion in words. An item takes its color from its bookmark or
 *  highlight, and matches any one of the chosen colors. */
function describeColors(colors: string[]): string {
  if (!colors.length) return "Item can have any color, or none.";
  const chosen = COLOR_NAMES.filter((color) => colors.includes(color));
  const names =
    chosen.length === COLOR_NAMES.length
      ? "any color"
      : new Intl.ListFormat("en", { type: "disjunction" }).format(chosen);
  return `Item must be bookmarked or highlighted in ${names}.`;
}

/**
 * A radio group drawn as joined buttons. The inputs are native radios, so the
 * arrow keys move the choice and a screen reader announces the group and each
 * choice.
 */
function Segmented<T extends string>({
  name,
  label,
  labelledBy,
  value,
  choices,
  disabled,
  onChange,
}: {
  name: string;
  label?: string;
  labelledBy?: string;
  value: T;
  choices: { value: T; label: string }[];
  disabled: boolean;
  onChange: (value: T) => void;
}) {
  return (
    <Box
      role="radiogroup"
      aria-label={label}
      aria-labelledby={labelledBy}
      data-testid={`smart-folder-${name}`}
      className={css.Segmented}
    >
      {choices.map((choice) => (
        <Box
          component="label"
          key={choice.value}
          className={css.Segment}
          sx={{
            color: disabled ? "text.disabled" : "text.primary",
            "&:has(input:checked)": {
              bgcolor: "var(--control-accent)",
              color: "var(--on-accent)",
            },
            "&:has(input:focus-visible)": { outlineColor: "var(--focus-ring)" },
          }}
        >
          <input
            type="radio"
            className={css.Input}
            name={name}
            value={choice.value}
            checked={value === choice.value}
            disabled={disabled}
            onChange={() => onChange(choice.value)}
          />
          {choice.label}
        </Box>
      ))}
    </Box>
  );
}

function SmartFolderForm({ folder }: { folder: SmartFolder | null }) {
  const { setEditing, editSmartFolder } = useSmartFolders();
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const topicsContext = useContext(TopicsContext);
  const tagsContext = useContext(TagsContext);
  const topics = topicsContext?.topics ?? [];
  const tags = tagsContext?.tags ?? [];
  const [name, setName] = useState(folder?.name ?? "");
  const [criteria, setCriteria] = useState<SmartFolderCriteria>({
    ...EMPTY_CRITERIA,
    ...folder?.criteria,
  });
  const [busy, setBusy] = useState(false);
  const disabled = busy || readOnly;
  const { setPin } = usePins();
  const target = folder
    ? ({ type: "smart-folder", id: folder.id } as const)
    : undefined;
  const shortcut = useShortcutSelection(target);

  const topicIds = new Set(topics.map((topic) => topic.id));
  const tagIds = new Set(tags.map((tag) => tag.id));
  const missing = missingCriteria(
    { id: "", name: "", criteria },
    topicIds,
    tagIds
  );
  // A list that has not loaded cannot show that a saved identity is gone.
  const unavailable =
    (topicsContext?.hasLoaded !== false && missing.topicIds.length > 0) ||
    (!!tagsContext?.hasLoaded && missing.tagIds.length > 0);
  const change = (patch: Partial<SmartFolderCriteria>) =>
    setCriteria((current) => ({ ...current, ...patch }));
  const close = () => {
    if (!busy) setEditing(undefined);
  };

  const submit = async (event: React.SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (disabled || !name.trim()) return;
    setBusy(true);
    try {
      await editSmartFolder({
        action: folder ? "save" : "create",
        folder: {
          id: folder?.id ?? crypto.randomUUID(),
          name: name.trim(),
          criteria,
        },
      });
      if (target) await shortcut.save(target);
      setEditing(undefined);
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };

  // Removing the shortcut removes the folder's definition with it.
  const remove = async () => {
    if (disabled || !target) return;
    setBusy(true);
    try {
      await setPin(target, false);
      setEditing(undefined);
    } catch (error) {
      pushError(error);
    } finally {
      setBusy(false);
    }
  };

  // Each selection is a removable chip. A saved identity that no longer exists
  // stays a chip, so that it can be removed, but is not offered as a suggestion.
  const multiple = (
    field: "topicIds" | "tagIds",
    id: string,
    placeholder: string,
    options: Option[],
    unavailableTitle: (id: string) => string
  ) => {
    const selected = criteria[field].map(
      (id) =>
        options.find((option) => option.id === id) ?? {
          id,
          title: unavailableTitle(id),
        }
    );
    return (
      <Autocomplete
        multiple
        // Its clear button would sit against the arrows; `match` has one.
        disableClearable
        id={id}
        popupIcon={<PopUpChevrons fontSize="small" />}
        fullWidth
        size="small"
        disabled={disabled}
        data-testid={`smart-folder-${field}`}
        options={options}
        value={selected}
        getOptionLabel={(option) => option.title}
        isOptionEqualToValue={(a, b) => a.id === b.id}
        filterSelectedOptions
        filterOptions={(candidates, { inputValue }) =>
          candidates.filter((option) =>
            tagNameComparison(option.title).includes(
              tagNameComparison(inputValue)
            )
          )
        }
        clearOnBlur={false}
        onChange={(_event, values) =>
          change({ [field]: values.map((option) => option.id) })
        }
        renderValue={(values, getItemProps) =>
          values.map((option, index) => {
            const { key, ...props } = getItemProps({ index });
            return (
              <Chip key={key} {...props} label={option.title} size="small" />
            );
          })
        }
        // Enter chooses a highlighted suggestion; it does not save the folder.
        onKeyDown={(event) => {
          if (event.key === "Enter") event.preventDefault();
        }}
        renderInput={(params) => (
          <TextField
            {...params}
            name={field}
            placeholder={selected.length ? undefined : placeholder}
            slotProps={{
              ...params.slotProps,
              htmlInput: { ...params.slotProps.htmlInput, ...TAG_NAME_INPUT },
            }}
          />
        )}
      />
    );
  };

  // Whether a result must match every selected Topic or Tag, or at least one.
  const match = (
    field: "topicMatch" | "tagMatch",
    selection: "topicIds" | "tagIds",
    fieldId: string,
    clearLabel: string,
    lead: string,
    rest: string,
    groupLabel: string
  ) => (
    <div className={css.Match}>
      <span aria-hidden>{lead}</span>
      <Segmented<SmartFolderMatch>
        name={field}
        label={groupLabel}
        value={criteria[field]}
        disabled={disabled}
        onChange={(value) => change({ [field]: value })}
        choices={[
          { value: "all", label: "all" },
          { value: "any", label: "any" },
        ]}
      />
      <span aria-hidden>{rest}</span>
      {criteria[selection].length > 0 && (
        <Button
          data-testid={`clear-${selection}`}
          aria-label={clearLabel}
          className={css.Clear}
          disabled={disabled}
          onClick={() => {
            change({ [selection]: [] });
            // The button goes away with the selection, so focus moves on.
            document.getElementById(fieldId)?.focus();
          }}
        >
          Clear
        </Button>
      )}
    </div>
  );

  return (
    <Sheet
      kind="editor"
      open
      onClose={close}
      transitionDuration={animate ? undefined : 0}
      aria-labelledby="smart-folder-title"
      aria-describedby="smart-folder-help"
    >
      <form onSubmit={submit} data-testid="smart-folder-form">
        <DialogTitle id="smart-folder-title">
          {folder ? "Edit Smart Folder" : "Create Smart Folder"}
        </DialogTitle>
        <DialogContent>
          <DialogForm>
            <DialogContentText id="smart-folder-help">
              Lists the articles and annotations that match every criterion you
              set. Leave a criterion empty to skip it.
            </DialogContentText>
            {unavailable && (
              <Alert severity="info" data-testid="smart-folder-unavailable">
                A saved Topic or Tag is unavailable. Remove it from the criteria
                to use this folder.
              </Alert>
            )}
            <FormRow label="Name">
              {({ id }) => (
                <TextField
                  id={id}
                  autoFocus
                  required
                  fullWidth
                  size="small"
                  name="smart-folder-name"
                  placeholder="e.g. Design reading"
                  value={name}
                  disabled={disabled}
                  onChange={(event) => setName(event.target.value)}
                />
              )}
            </FormRow>
            <FormRow label="Topics" startsGroup>
              {({ id }) => (
                <>
                  {multiple(
                    "topicIds",
                    id,
                    "Any Topic",
                    topics.map((topic) => ({
                      id: topic.id,
                      title: topic.title,
                    })),
                    (id) =>
                      topicsContext?.hasLoaded === false
                        ? `Topic (${id})`
                        : `Unavailable Topic (${id})`
                  )}
                  {match(
                    "topicMatch",
                    "topicIds",
                    id,
                    "Clear Topics",
                    "Match",
                    "of these",
                    "Topics an item must be in"
                  )}
                </>
              )}
            </FormRow>
            <FormRow label="Tags" startsGroup>
              {({ id }) => (
                <>
                  {multiple(
                    "tagIds",
                    id,
                    "Any Tag",
                    sortTagsByName(tags).map((tag) => ({
                      id: tag.id,
                      title: tag.title,
                    })),
                    (id) =>
                      tagsContext?.hasLoaded
                        ? `Unavailable Tag (${id})`
                        : `Tag (${id})`
                  )}
                  {match(
                    "tagMatch",
                    "tagIds",
                    id,
                    "Clear Tags",
                    "Match",
                    "of these",
                    "Tags an item must have"
                  )}
                </>
              )}
            </FormRow>
            <FormRow label="Read status" startsGroup>
              {({ labelId }) => (
                <Segmented<"" | "unread" | "read">
                  name="read-status"
                  labelledBy={labelId}
                  value={criteria.readStatus ?? ""}
                  disabled={disabled}
                  onChange={(value) => change({ readStatus: value || null })}
                  choices={[
                    { value: "", label: "Any" },
                    { value: "unread", label: "Unread" },
                    { value: "read", label: "Read" },
                  ]}
                />
              )}
            </FormRow>
            <FormRow label="Color" startsGroup>
              {({ id, labelId }) => (
                <>
                  <div
                    role="group"
                    aria-labelledby={labelId}
                    aria-describedby={`${id}-help`}
                    data-testid="smart-folder-colors"
                    className={css.Swatches}
                  >
                    {COLOR_NAMES.map((color) => {
                      const chosen = criteria.colors.includes(color);
                      return (
                        <SwatchButton
                          key={color}
                          aria-label={colorTitle(color)}
                          aria-pressed={chosen}
                          data-color={color}
                          disabled={disabled}
                          className={css.SwatchButton}
                          onClick={() =>
                            change({
                              colors: chosen
                                ? criteria.colors.filter((c) => c !== color)
                                : [...criteria.colors, color],
                            })
                          }
                        >
                          <span
                            className={`${css.Swatch} ${colorCss[color]}`}
                          />
                        </SwatchButton>
                      );
                    })}
                  </div>
                  <FormHelp id={`${id}-help`}>
                    {describeColors(criteria.colors)}
                  </FormHelp>
                </>
              )}
            </FormRow>
            {target && (
              <ShortcutDestination
                allowNone={false}
                value={shortcut.value}
                onChange={shortcut.change}
                disabled={disabled}
              />
            )}
          </DialogForm>
        </DialogContent>
        <DialogActions>
          {target && (
            <Button
              data-testid="delete"
              variant="destructive"
              sx={{ mr: "auto" }}
              disabled={disabled}
              onClick={() => void remove()}
            >
              Delete
            </Button>
          )}
          <Button data-testid="cancel" onClick={close} disabled={busy}>
            {readOnly ? "Close" : "Cancel"}
          </Button>
          <Button
            variant="primary"
            data-testid="save"
            type="submit"
            disabled={disabled || !name.trim()}
          >
            {folder ? "Save" : "Create Smart Folder"}
          </Button>
        </DialogActions>
      </form>
    </Sheet>
  );
}
