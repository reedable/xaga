import {
  Alert,
  Autocomplete,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  FormControl,
  FormControlLabel,
  FormLabel,
  MenuItem,
  Radio,
  RadioGroup,
  TextField,
  useMediaQuery,
} from "@mui/material";
import { useContext, useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import TopicsContext from "../../providers/TopicsContext";
import {
  EMPTY_CRITERIA,
  missingCriteria,
  type SmartFolder,
  type SmartFolderCriteria,
} from "../../smartFolders";
import { sortTagsByName, tagNameComparison } from "../../utils/tags";

const COLORS = ["red", "orange", "yellow", "green", "blue", "violet"];

export default function SmartFolderDialog() {
  const { editing } = useSmartFolders();
  return editing === undefined ? null : (
    <SmartFolderForm key={editing?.id ?? "new"} folder={editing} />
  );
}

type Option = { id: string; title: string };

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
  const [criteria, setCriteria] = useState(folder?.criteria ?? EMPTY_CRITERIA);
  const [busy, setBusy] = useState(false);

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
  const range = criteria.dateRange;
  const incompleteRange =
    range?.type === "absolute" &&
    (!range.first || !range.last || range.first > range.last);
  const change = (patch: Partial<SmartFolderCriteria>) =>
    setCriteria((current) => ({ ...current, ...patch }));
  const close = () => {
    if (!busy) setEditing(undefined);
  };

  const submit = async (event: React.SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy || readOnly || !name.trim() || incompleteRange) return;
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
    field: "topicIds" | "tagIds" | "colors",
    label: string,
    anyLabel: string,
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
        disabled={busy || readOnly}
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
            margin="dense"
            name={field}
            label={label}
            helperText={selected.length ? undefined : anyLabel}
            slotProps={{
              ...params.slotProps,
              inputLabel: { ...params.slotProps.inputLabel, shrink: true },
            }}
          />
        )}
      />
    );
  };

  const single = (
    id: string,
    label: string,
    value: string,
    options: [string, string][],
    onChange: (value: string) => void
  ) => (
    <TextField
      select
      fullWidth
      margin="dense"
      name={id}
      data-testid={`smart-folder-${id}`}
      label={label}
      value={value}
      disabled={busy || readOnly}
      slotProps={{
        select: { displayEmpty: true },
        inputLabel: { shrink: true },
      }}
      onChange={(event) => onChange(event.target.value)}
    >
      {options.map(([option, title]) => (
        <MenuItem key={option} value={option}>
          {title}
        </MenuItem>
      ))}
    </TextField>
  );

  return (
    <Dialog
      open
      fullWidth
      maxWidth="xs"
      onClose={close}
      transitionDuration={animate ? undefined : 0}
      aria-labelledby="smart-folder-title"
      aria-describedby="smart-folder-help"
    >
      <form onSubmit={submit} data-testid="smart-folder-form">
        <DialogTitle id="smart-folder-title">
          {folder ? "Smart Folder" : "Create Smart Folder"}
        </DialogTitle>
        <DialogContent>
          <DialogContentText id="smart-folder-help" sx={{ mb: 1 }}>
            Name is required. Every criterion is optional, and a criterion left
            on Any does not restrict the results. A result must match every
            criterion you set.
          </DialogContentText>
          {unavailable && (
            <Alert severity="info" data-testid="smart-folder-unavailable">
              A saved Topic or Tag is unavailable. Remove it from the criteria
              to use this folder.
            </Alert>
          )}
          <TextField
            autoFocus
            required
            fullWidth
            margin="dense"
            name="smart-folder-name"
            label="Name"
            value={name}
            disabled={busy || readOnly}
            onChange={(event) => setName(event.target.value)}
          />
          {multiple(
            "topicIds",
            "In all of these Topics",
            "Any Topic",
            topics.map((topic) => ({ id: topic.id, title: topic.title })),
            (id) =>
              topicsContext?.hasLoaded === false
                ? `Topic (${id})`
                : `Unavailable Topic (${id})`
          )}
          {multiple(
            "tagIds",
            "Has all of these Tags",
            "Any Tag",
            sortTagsByName(tags).map((tag) => ({
              id: tag.id,
              title: tag.name,
            })),
            (id) =>
              tagsContext?.hasLoaded ? `Unavailable Tag (${id})` : `Tag (${id})`
          )}
          <FormControl
            fullWidth
            margin="dense"
            disabled={busy || readOnly}
            data-testid="smart-folder-read-status"
          >
            <FormLabel id="smart-folder-read-status-label">
              Read status
            </FormLabel>
            <RadioGroup
              row
              name="read-status"
              aria-labelledby="smart-folder-read-status-label"
              value={criteria.readStatus ?? ""}
              onChange={(event) =>
                change({
                  readStatus: (event.target.value ||
                    null) as SmartFolderCriteria["readStatus"],
                })
              }
            >
              <FormControlLabel value="" control={<Radio />} label="Any" />
              <FormControlLabel
                value="unread"
                control={<Radio />}
                label="Unread"
              />
              <FormControlLabel value="read" control={<Radio />} label="Read" />
            </RadioGroup>
          </FormControl>
          {multiple(
            "colors",
            "Any of these colors",
            "Any color",
            COLORS.map((color) => ({
              id: color,
              title: color[0].toUpperCase() + color.slice(1),
            })),
            (id) => id
          )}
          {single(
            "document-type",
            "Document type",
            criteria.documentType ?? "",
            [
              ["", "Any"],
              ["text", "Text"],
              ["pdf", "PDF"],
            ],
            (value) =>
              change({
                documentType: (value ||
                  null) as SmartFolderCriteria["documentType"],
              })
          )}
          {single(
            "date-range",
            "Date",
            range?.type ?? "",
            [
              ["", "Any time"],
              ["lastSevenDays", "Last 7 days"],
              ["lastThirtyDays", "Last 30 days"],
              ["absolute", "Between two dates"],
            ],
            (value) =>
              change({
                dateRange: !value
                  ? null
                  : value === "absolute"
                    ? { type: value, first: "", last: "" }
                    : { type: value as "lastSevenDays" | "lastThirtyDays" },
              })
          )}
          {range?.type === "absolute" &&
            (["first", "last"] as const).map((bound) => (
              <TextField
                key={bound}
                type="date"
                required
                fullWidth
                margin="dense"
                name={`date-${bound}`}
                label={bound === "first" ? "First day" : "Last day"}
                value={range[bound]}
                disabled={busy || readOnly}
                slotProps={{ inputLabel: { shrink: true } }}
                onChange={(event) =>
                  change({
                    dateRange: { ...range, [bound]: event.target.value },
                  })
                }
              />
            ))}
        </DialogContent>
        <DialogActions>
          <Button data-testid="cancel" onClick={close} disabled={busy}>
            {readOnly ? "Close" : "Cancel"}
          </Button>
          <Button
            data-testid="save"
            type="submit"
            disabled={busy || readOnly || !name.trim() || incompleteRange}
          >
            {folder ? "Save" : "Create Smart Folder"}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
