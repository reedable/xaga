import { Close } from "@mui/icons-material";
import {
  Alert,
  Autocomplete,
  Box,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  Divider,
  TextField,
  Typography,
  useMediaQuery,
} from "@mui/material";
import { Button } from "../controls/Button";
import { SwatchButton } from "../controls/SwatchButton";
import { IconButton } from "../controls/IconButton";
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
import { sortTagsByName, tagNameComparison } from "../../utils/tags";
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

/** One row of the form: a label beside its control. */
function Row({
  id,
  label,
  children,
}: {
  id: string;
  label: string;
  children: React.ReactNode;
}) {
  return (
    <div className={css.Row}>
      <Typography id={id} component="span" className={css.Label}>
        {label}
      </Typography>
      <div className={css.Control}>{children}</div>
    </div>
  );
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
      sx={{ borderColor: "divider" }}
    >
      {choices.map((choice) => (
        <Box
          component="label"
          key={choice.value}
          className={css.Segment}
          sx={{
            color: disabled ? "text.disabled" : "text.primary",
            "&:has(input:checked)": {
              bgcolor: disabled ? "action.disabledBackground" : "primary.main",
              color: disabled ? "text.disabled" : "primary.contrastText",
            },
            "&:has(input:focus-visible)": { outlineColor: "primary.main" },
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
    labelId: string,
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
              htmlInput: {
                ...params.slotProps.htmlInput,
                "aria-labelledby": labelId,
              },
            }}
          />
        )}
      />
    );
  };

  // Whether a result must match every selected Topic or Tag, or at least one.
  const match = (
    field: "topicMatch" | "tagMatch",
    lead: string,
    rest: string,
    groupLabel: string
  ) => (
    <Typography
      component="div"
      variant="body2"
      color="text.secondary"
      className={css.Match}
    >
      <span aria-hidden>{lead}</span>
      <Segmented<SmartFolderMatch>
        name={field}
        label={groupLabel}
        value={criteria[field]}
        disabled={disabled}
        onChange={(value) => change({ [field]: value })}
        choices={[
          { value: "all", label: "all" },
          { value: "any", label: "at least one" },
        ]}
      />
      <span aria-hidden>{rest}</span>
    </Typography>
  );

  return (
    <Dialog
      open
      fullWidth
      maxWidth="sm"
      onClose={close}
      transitionDuration={animate ? undefined : 0}
      aria-labelledby="smart-folder-title"
      aria-describedby="smart-folder-help"
    >
      <form onSubmit={submit} data-testid="smart-folder-form">
        <DialogTitle id="smart-folder-title" className={css.Title}>
          {folder ? "Smart Folder" : "Create Smart Folder"}

          <span title="Close">
            <IconButton
              aria-label="Close"
              data-testid="close"
              onClick={close}
              disabled={busy}
              size="small"
            >
              <Close fontSize="small" />
            </IconButton>
          </span>
        </DialogTitle>
        <DialogContent>
          <DialogContentText id="smart-folder-help" variant="body2">
            Lists the articles and annotations that match every criterion you
            set. Leave a criterion empty to skip it.
          </DialogContentText>
          {unavailable && (
            <Alert
              severity="info"
              data-testid="smart-folder-unavailable"
              className={css.Alert}
            >
              A saved Topic or Tag is unavailable. Remove it from the criteria
              to use this folder.
            </Alert>
          )}
          <Row id="smart-folder-name-label" label="Name">
            <TextField
              autoFocus
              required
              fullWidth
              size="small"
              name="smart-folder-name"
              placeholder="e.g. Design reading"
              value={name}
              disabled={disabled}
              onChange={(event) => setName(event.target.value)}
              slotProps={{
                htmlInput: { "aria-labelledby": "smart-folder-name-label" },
              }}
            />
          </Row>
          <Divider sx={{ mt: 2.5 }} />
          <Typography
            variant="overline"
            component="h3"
            color="text.secondary"
            sx={{ display: "block", mt: 1.5, mb: -0.5 }}
          >
            Criteria
          </Typography>
          <Row id="smart-folder-topics-label" label="Topics">
            {multiple(
              "topicIds",
              "smart-folder-topics-label",
              "Any Topic",
              topics.map((topic) => ({ id: topic.id, title: topic.title })),
              (id) =>
                topicsContext?.hasLoaded === false
                  ? `Topic (${id})`
                  : `Unavailable Topic (${id})`
            )}
            {match(
              "topicMatch",
              "Item must be in",
              "of these Topics",
              "Topics an item must be in"
            )}
          </Row>
          <Row id="smart-folder-tags-label" label="Tags">
            {multiple(
              "tagIds",
              "smart-folder-tags-label",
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
              "Item must have",
              "of these Tags",
              "Tags an item must have"
            )}
          </Row>
          <Row id="smart-folder-read-status-label" label="Read status">
            <Segmented<"" | "unread" | "read">
              name="read-status"
              labelledBy="smart-folder-read-status-label"
              value={criteria.readStatus ?? ""}
              disabled={disabled}
              onChange={(value) => change({ readStatus: value || null })}
              choices={[
                { value: "", label: "Any" },
                { value: "unread", label: "Unread" },
                { value: "read", label: "Read" },
              ]}
            />
          </Row>
          <Row id="smart-folder-colors-label" label="Color">
            <div
              role="group"
              aria-labelledby="smart-folder-colors-label"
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
                    <span className={`${css.Swatch} ${colorCss[color]}`} />
                  </SwatchButton>
                );
              })}
            </div>
          </Row>
          {target && (
            <>
              <Divider sx={{ mt: 2.5, mb: 2 }} />
              <ShortcutDestination
                allowNone={false}
                value={shortcut.value}
                onChange={shortcut.change}
                disabled={disabled}
              />
            </>
          )}
        </DialogContent>
        <Divider />
        <DialogActions className={css.Actions}>
          {target && (
            <Button
              data-testid="delete"
              color="error"
              sx={{ mr: "auto" }}
              disabled={disabled}
              onClick={() => void remove()}
            >
              Delete
            </Button>
          )}
          <Button
            variant="outlined"
            data-testid="cancel"
            onClick={close}
            disabled={busy}
          >
            {readOnly ? "Close" : "Cancel"}
          </Button>
          <Button
            variant="contained"
            data-testid="save"
            type="submit"
            disabled={disabled || !name.trim()}
          >
            {folder ? "Save" : "Create Smart Folder"}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
