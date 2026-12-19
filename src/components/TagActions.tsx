import { MoreVert } from "@mui/icons-material";
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  IconButton,
  Menu,
  MenuItem,
  TextField,
  Tooltip,
  useMediaQuery,
} from "@mui/material";
import { useContext, useRef, useState } from "react";
import type { Tag } from "../domain";
import { usePlatform } from "../platform/Platform";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { useErrorSink } from "../hooks/useErrorSink";
import { useTags } from "../providers/TagsContext";
import { PinsContext } from "../providers/PinsContext";
import ShortcutForm from "./dialogs/ShortcutForm";
import { useShortcutLabel } from "./dialogs/useShortcutLabel";
import { isAppError } from "../platform/errors";
import { tagNameComparison } from "../utils/tags";
import css from "./TagActions.module.css";
import SmartFolderImpact from "./SmartFolderImpact";
import type { SmartFolder } from "../smartFolders";

export function TagActions({ tag }: { tag: Tag }) {
  const platform = usePlatform();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { tags = [], renaming = [], deleting = [], merging = [] } = useTags();
  const { pushError } = useErrorSink();
  const trigger = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [open, setOpen] = useState(false);
  const [deletingDialog, setDeletingDialog] = useState(false);
  const [shortcutDialog, setShortcutDialog] = useState(false);
  const pinned =
    useContext(PinsContext)?.pins.some(
      (pin) => pin.type === "tag" && pin.id === tag.id
    ) ?? false;
  const [mergeTarget, setMergeTarget] = useState<Tag | null>(null);
  const [name, setName] = useState(tag.name);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  // What the open confirmation shows; the backend refuses if it is out of date.
  const [impact, setImpact] = useState<{
    losingId: string;
    folders: SmartFolder[];
  }>();
  const pending = useRef(false);
  const shortcutLabel = useShortcutLabel(tag.name, {
    type: "tag",
    id: tag.id,
  });
  const isDeleting = deleting.includes(tag.id);
  const isMerging = merging.some((merge) =>
    [merge.sourceId, merge.destinationId].includes(tag.id)
  );
  const busy = renaming.includes(tag.id) || isDeleting || isMerging;
  const destination =
    tags.find((item) => item.id === mergeTarget?.id) ?? mergeTarget;
  const destinationBusy =
    !!destination &&
    (renaming.includes(destination.id) ||
      deleting.includes(destination.id) ||
      merging.some((merge) =>
        [merge.sourceId, merge.destinationId].includes(destination.id)
      ));
  const deleteImpact = async () => {
    setImpact(undefined);
    setImpact({
      losingId: tag.id,
      folders: await platform.listSmartFoldersReferencing({ tagId: tag.id }),
    });
  };
  const mergeImpact = async (destinationId: string) => {
    setImpact(undefined);
    const losingId = await platform.previewTagMerge(tag.id, destinationId);
    setImpact({
      losingId,
      folders: await platform.listSmartFoldersReferencing({ tagId: losingId }),
    });
  };
  const impactChanged = (cause: unknown) =>
    isAppError(cause) &&
    ["tags:impact-changed", "smart-folder:impact-changed"].includes(cause.code);
  const close = () => {
    if (!pending.current) {
      setOpen(false);
      setDeletingDialog(false);
      setMergeTarget(null);
    }
  };
  const submit = async (event: React.SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (pending.current || readOnly || busy || !name.trim()) return;
    pending.current = true;
    setSaving(true);
    setError("");
    try {
      await platform.renameTag(tag.id, name.trim());
      setOpen(false);
    } catch (cause) {
      if (isAppError(cause) && cause.code === "tags:collision") {
        try {
          const snapshot = await platform.readTagStatus(
            new AbortController().signal
          );
          const target = snapshot.tags.find(
            (item) =>
              item.id !== tag.id &&
              tagNameComparison(item.name) === tagNameComparison(name)
          );
          if (target) {
            setMergeTarget(target);
            await mergeImpact(target.id);
          } else setError(cause.message);
        } catch (error) {
          pushError(error);
        }
      } else if (
        isAppError(cause) &&
        ["tags:invalid-name", "tags:busy"].includes(cause.code)
      ) {
        setError(cause.message);
      } else {
        pushError(cause);
      }
    } finally {
      pending.current = false;
      setSaving(false);
    }
  };
  const confirmDelete = async () => {
    if (!impact || pending.current || readOnly || busy) return;
    pending.current = true;
    setSaving(true);
    try {
      await platform.deleteTag(
        tag.id,
        impact.folders.map((folder) => folder.id)
      );
      setDeletingDialog(false);
    } catch (cause) {
      if (impactChanged(cause)) await deleteImpact().catch(pushError);
      pushError(cause);
    } finally {
      pending.current = false;
      setSaving(false);
    }
  };
  const confirmMerge = async () => {
    if (
      !destination ||
      !impact ||
      pending.current ||
      readOnly ||
      busy ||
      destinationBusy
    )
      return;
    pending.current = true;
    setSaving(true);
    setError("");
    try {
      await platform.mergeTags(
        tag.id,
        destination.id,
        impact.losingId,
        impact.folders.map((folder) => folder.id)
      );
      setOpen(false);
      setMergeTarget(null);
    } catch (cause) {
      if (impactChanged(cause)) {
        await mergeImpact(destination.id).catch(pushError);
        setError((cause as { message: string }).message);
      } else if (isAppError(cause) && cause.code === "tags:busy")
        setError(cause.message);
      else pushError(cause);
    } finally {
      pending.current = false;
      setSaving(false);
    }
  };
  return (
    <>
      <Tooltip
        title={`Actions for ${tag.name}`}
        slotProps={{ transition: { timeout: animate ? undefined : 0 } }}
      >
        <IconButton
          ref={trigger}
          size="small"
          className={css.Trigger}
          data-tag-action
          data-row-action
          aria-label={`Actions for ${tag.name}`}
          aria-haspopup="menu"
          aria-expanded={!!anchor}
          onMouseDown={(event) => event.stopPropagation()}
          onKeyDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            setAnchor(event.currentTarget);
          }}
        >
          <MoreVert fontSize="small" />
        </IconButton>
      </Tooltip>
      <Menu
        transitionDuration={animate ? "auto" : 0}
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        onClick={(event) => event.stopPropagation()}
      >
        <MenuItem
          data-testid="edit-tag"
          disabled={readOnly || busy}
          onClick={() => {
            setAnchor(null);
            setName(tag.name);
            setError("");
            setMergeTarget(null);
            setOpen(true);
          }}
        >
          {isMerging
            ? `Merging “${tag.name}”…`
            : renaming.includes(tag.id)
              ? `Renaming “${tag.name}”…`
              : isDeleting
                ? `Deleting “${tag.name}”…`
                : `Edit “${tag.name}”`}
        </MenuItem>
        <MenuItem
          data-testid="tag-shortcut"
          disabled={readOnly || isDeleting || isMerging}
          onClick={() => {
            setAnchor(null);
            setShortcutDialog(true);
          }}
        >
          {shortcutLabel}
        </MenuItem>
      </Menu>
      <Dialog
        transitionDuration={animate ? undefined : 0}
        open={deletingDialog}
        onClose={close}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => trigger.current?.focus() } }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`delete-${tag.id}`}
        aria-describedby={`delete-description-${tag.id}`}
      >
        <DialogTitle id={`delete-${tag.id}`}>Delete tag</DialogTitle>
        <DialogContent>
          <DialogContentText id={`delete-description-${tag.id}`}>
            Delete “{tag.name}” and its article and annotation assignments?
            Articles and annotations will remain intact.
          </DialogContentText>
          {pinned && (
            <DialogContentText sx={{ mt: 2 }} data-testid="pinned-warning">
              “{tag.name}” is pinned to Shortcuts. Its shortcut will stay as
              “Shortcut unavailable” until you remove it.
            </DialogContentText>
          )}
          <SmartFolderImpact
            folders={impact?.folders ?? []}
            retirement={{ kind: "delete", tagId: tag.id, tagName: tag.name }}
          />
        </DialogContent>
        <DialogActions>
          <Button
            data-testid="cancel"
            autoFocus
            disabled={saving}
            onClick={close}
          >
            Cancel
          </Button>
          <Button
            data-testid="delete"
            color="error"
            disabled={saving || busy || readOnly || !impact}
            onClick={() => void confirmDelete()}
          >
            Delete
          </Button>
        </DialogActions>
      </Dialog>
      <Dialog
        transitionDuration={animate ? undefined : 0}
        open={shortcutDialog}
        onClose={() => setShortcutDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => trigger.current?.focus() } }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`shortcut-${tag.id}`}
      >
        <ShortcutForm
          name={tag.name}
          target={{ type: "tag", id: tag.id }}
          titleId={`shortcut-${tag.id}`}
          onClose={() => setShortcutDialog(false)}
        />
      </Dialog>
      <Dialog
        transitionDuration={animate ? undefined : 0}
        open={open}
        onClose={close}
        disableRestoreFocus
        slotProps={{
          transition: {
            // The delete confirmation returns focus itself.
            onExited: () => {
              if (!deletingDialog) trigger.current?.focus();
            },
          },
        }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`rename-${tag.id}`}
      >
        <form
          onSubmit={
            destination
              ? (event) => {
                  event.preventDefault();
                  void confirmMerge();
                }
              : submit
          }
        >
          <DialogTitle id={`rename-${tag.id}`}>
            {destination ? "Merge tags" : "Edit tag"}
          </DialogTitle>
          <DialogContent>
            {destination ? (
              <>
                <DialogContentText>
                  Combine “{tag.name}” and “{destination.name}” into a single
                  tag named <strong>“{destination.name}”</strong>.
                </DialogContentText>
                <DialogContentText sx={{ mt: 2 }}>
                  This cannot be undone.
                  {destinationBusy && " Waiting for tag changes to finish."}
                  {error && <span role="alert"> {error}</span>}
                </DialogContentText>
                <SmartFolderImpact
                  folders={impact?.folders ?? []}
                  retirement={
                    impact && {
                      kind: "merge",
                      tagId: impact.losingId,
                      survivorName: destination.name,
                    }
                  }
                />
              </>
            ) : (
              <TextField
                autoFocus
                margin="dense"
                label="Tag name"
                fullWidth
                value={name}
                disabled={saving}
                error={!!error}
                helperText={error || undefined}
                onChange={(event) => {
                  setName(event.target.value);
                  setError("");
                }}
              />
            )}
          </DialogContent>
          <DialogActions>
            {!destination && (
              <Button
                data-testid="delete-tag"
                color="error"
                disabled={saving || busy || readOnly}
                sx={{ mr: "auto" }}
                onClick={() => {
                  setOpen(false);
                  setDeletingDialog(true);
                  void deleteImpact().catch(pushError);
                }}
              >
                Delete
              </Button>
            )}
            <Button
              data-testid="cancel"
              autoFocus={!!destination}
              disabled={saving}
              onClick={close}
            >
              Cancel
            </Button>
            <Button
              data-testid={destination ? "merge" : "rename"}
              type="submit"
              disabled={
                saving ||
                busy ||
                readOnly ||
                (destination ? destinationBusy || !impact : !name.trim())
              }
            >
              {destination ? "Merge" : "Save"}
            </Button>
          </DialogActions>
        </form>
      </Dialog>
    </>
  );
}
