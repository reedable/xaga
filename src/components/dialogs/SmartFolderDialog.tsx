import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  TextField,
  useMediaQuery,
} from "@mui/material";
import { useContext, useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import TopicsContext from "../../providers/TopicsContext";
import { sortTagsByName } from "../../utils/tags";
import {
  EMPTY_CRITERIA,
  missingCriteria,
  type SmartFolder,
  type SmartFolderCriteria,
} from "../../smartFolders";

const COLORS = ["red", "orange", "yellow", "green", "blue", "violet"];

export default function SmartFolderDialog() {
  const { editing } = useSmartFolders();
  return editing === undefined ? null : (
    <SmartFolderForm key={editing?.id ?? "new"} folder={editing} />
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
  const [criteria, setCriteria] = useState(folder?.criteria ?? EMPTY_CRITERIA);
  const [busy, setBusy] = useState(false);

  const topicIds = new Set(topics.map((topic) => topic.id));
  const tagIds = new Set(tags.map((tag) => tag.id));
  const missing = missingCriteria(
    { id: "", name: "", criteria },
    topicIds,
    tagIds
  );
  // Saved unavailable options stay listed after deselection, so an open menu
  // does not remove the focused option.
  const saved = missingCriteria(
    folder ?? { id: "", name: "", criteria },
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

  const multiple = (
    field: "topicIds" | "tagIds" | "colors",
    label: string,
    options: { id: string; title: string }[]
  ) => (
    <TextField
      select
      fullWidth
      margin="dense"
      name={field}
      data-testid={`smart-folder-${field}`}
      label={label}
      value={criteria[field]}
      disabled={busy || readOnly}
      slotProps={{ select: { multiple: true } }}
      onChange={(event) =>
        change({ [field]: event.target.value as unknown as string[] })
      }
    >
      {options.map((option) => (
        <MenuItem key={option.id} value={option.id}>
          {option.title}
        </MenuItem>
      ))}
    </TextField>
  );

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
    >
      <form onSubmit={submit} data-testid="smart-folder-form">
        <DialogTitle id="smart-folder-title">
          {folder ? "Smart Folder" : "Create Smart Folder"}
        </DialogTitle>
        <DialogContent>
          {unavailable && (
            <Alert severity="info" data-testid="smart-folder-unavailable">
              A saved Topic or Tag is unavailable. Remove it from the criteria
              to use this folder.
            </Alert>
          )}
          <TextField
            autoFocus
            fullWidth
            margin="dense"
            name="smart-folder-name"
            label="Name"
            value={name}
            disabled={busy || readOnly}
            onChange={(event) => setName(event.target.value)}
          />
          {multiple("topicIds", "In all of these Topics", [
            ...topics,
            ...saved.topicIds.map((id) => ({
              id,
              title:
                topicsContext?.hasLoaded === false
                  ? `Topic (${id})`
                  : `Unavailable Topic (${id})`,
            })),
          ])}
          {multiple("tagIds", "Has all of these Tags", [
            ...sortTagsByName(tags).map((tag) => ({
              id: tag.id,
              title: tag.name,
            })),
            ...saved.tagIds.map((id) => ({
              id,
              title: tagsContext?.hasLoaded
                ? `Unavailable Tag (${id})`
                : `Tag (${id})`,
            })),
          ])}
          {single(
            "read-status",
            "Read status",
            criteria.readStatus ?? "",
            [
              ["", "Any"],
              ["unread", "Unread"],
              ["read", "Read"],
            ],
            (value) =>
              change({
                readStatus: (value ||
                  null) as SmartFolderCriteria["readStatus"],
              })
          )}
          {multiple(
            "colors",
            "Any of these colors",
            COLORS.map((color) => ({
              id: color,
              title: color[0].toUpperCase() + color.slice(1),
            }))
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
