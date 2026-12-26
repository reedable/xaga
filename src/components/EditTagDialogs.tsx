import {
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  TextField,
  useMediaQuery,
} from "@mui/material";
import { Sheet } from "./controls/Sheet";
import DeleteAlert from "./dialogs/DeleteAlert";
import { Button } from "./controls/Button";
import { DialogForm, FormHelp, FormRow } from "./controls/DialogForm";
import { useContext, useRef, useState } from "react";
import type { Tag } from "../domain";
import { usePlatform } from "../platform/Platform";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { useErrorSink } from "../hooks/useErrorSink";
import { useTags } from "../providers/TagsContext";
import { FavoritesContext } from "../providers/FavoritesContext";
import FavoriteDestination, {
  useFavoriteSelection,
} from "./dialogs/FavoriteDestination";
import { isAppError } from "../platform/errors";
import { tagNameComparison } from "../utils/tags";
import { LITERAL_INPUT } from "../utils/literalInput";
import SmartFolderImpact from "./SmartFolderImpact";
import type { SmartFolder } from "../smartFolders";

/**
 * Edits a Tag: its name, merging into the Tag whose name it collides with, its
 * Favorite destination, and Delete with its confirmation. Also exports its articles,
 * which a read-only library allows.
 */
export function EditTagDialogs({
  tag,
  open,
  onClose,
  onExited,
}: {
  tag: Tag;
  open: boolean;
  onClose: () => void;
  /** Called once the dialogs have closed, to return focus. */
  onExited?: () => void;
}) {
  const platform = usePlatform();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const { tags = [], renaming = [], deleting = [], merging = [] } = useTags();
  const { pushError } = useErrorSink();
  const favorited =
    useContext(FavoritesContext)?.favorites.some(
      (favorite) => favorite.type === "tag" && favorite.id === tag.id
    ) ?? false;
  const target = { type: "tag", id: tag.id } as const;
  const favorite = useFavoriteSelection(target);
  const [mergeTarget, setMergeTarget] = useState<Tag | null>(null);
  const [name, setName] = useState(tag.title);
  const [phase, setPhase] = useState<"edit" | "delete">("edit");
  const [wasOpen, setWasOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  // What the open confirmation shows; the backend refuses if it is out of date.
  const [impact, setImpact] = useState<{
    losingId: string;
    folders: SmartFolder[];
  }>();
  const pending = useRef(false);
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
      onClose();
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
      await favorite.save(target);
      favorite.reset();
      await platform.renameTag(tag.id, name.trim());
      onClose();
    } catch (cause) {
      if (isAppError(cause) && cause.code === "tags:collision") {
        try {
          const snapshot = await platform.readTagStatus(
            new AbortController().signal
          );
          const target = snapshot.tags.find(
            (item) =>
              item.id !== tag.id &&
              tagNameComparison(item.title) === tagNameComparison(name)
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
      onClose();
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
      onClose();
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
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setPhase("edit");
      setName(tag.title);
      setError("");
      setMergeTarget(null);
      favorite.reset();
    }
  }
  return (
    <>
      <DeleteAlert
        kind="Tag"
        name={tag.title}
        busy={saving}
        disabled={busy || readOnly || !impact}
        onCancel={close}
        onDelete={() => void confirmDelete()}
        transitionDuration={animate ? undefined : 0}
        open={open && phase === "delete"}
        disableRestoreFocus
        slotProps={{ transition: { onExited } }}
        onClick={(event) => event.stopPropagation()}
      >
        {favorited && (
          <DialogContentText sx={{ mt: 2 }} data-testid="favorited-warning">
            “{tag.title}” is in Favorites. Its favorite will stay as “Favorite
            Unavailable” until you remove it.
          </DialogContentText>
        )}
        <SmartFolderImpact
          folders={impact?.folders ?? []}
          retirement={{ kind: "delete", tagId: tag.id, tagName: tag.title }}
        />
      </DeleteAlert>
      <Sheet
        kind="editor"
        transitionDuration={animate ? undefined : 0}
        // The merge question is an alert in the place of the form.
        data-alert={destination ? "" : undefined}
        open={open && phase === "edit"}
        onClose={close}
        disableRestoreFocus
        slotProps={{
          transition: {
            // The delete confirmation returns focus itself.
            onExited: () => {
              if (phase === "edit") onExited?.();
            },
          },
        }}
        onClick={(event) => event.stopPropagation()}
        aria-labelledby={`rename-${tag.id}`}
      >
        <form onSubmit={submit}>
          <DialogTitle id={`rename-${tag.id}`}>
            {destination ? "Merge Tags?" : "Edit Tag"}
          </DialogTitle>
          <DialogContent>
            {destination ? (
              <>
                <DialogContentText>
                  Combine “{tag.title}” and “{destination.title}” into a single
                  tag named <strong>“{destination.title}”</strong>. Everything
                  with either tag will stay in your library and have the merged
                  tag.
                </DialogContentText>
                <DialogContentText sx={{ mt: 2 }}>
                  Xaga won’t keep a record of which tag each item had. You can’t
                  undo this action.
                  {destinationBusy && " Waiting for tag changes to finish."}
                  {error && <span role="alert"> {error}</span>}
                </DialogContentText>
                <SmartFolderImpact
                  folders={impact?.folders ?? []}
                  retirement={
                    impact && {
                      kind: "merge",
                      tagId: impact.losingId,
                      survivorName: destination.title,
                    }
                  }
                />
              </>
            ) : (
              <DialogForm>
                <FormRow label="Tag name">
                  {({ id }) => (
                    <TextField
                      id={id}
                      autoFocus
                      fullWidth
                      slotProps={{ htmlInput: LITERAL_INPUT }}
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
                </FormRow>
                <FormRow label="Articles" startsGroup>
                  {({ id }) => (
                    <>
                      <Button
                        data-testid="export-tag"
                        aria-describedby={`${id}-help`}
                        disabled={saving || isDeleting}
                        sx={{ alignSelf: "start" }}
                        onClick={() =>
                          void platform
                            .exportTaggedArticles(tag.id)
                            .catch(pushError)
                        }
                      >
                        Export Articles…
                      </Button>
                      <FormHelp id={`${id}-help`}>
                        Saves a bookmarks file with links to the articles and
                        the names of all their tags.
                      </FormHelp>
                    </>
                  )}
                </FormRow>

                <FavoriteDestination
                  value={favorite.value}
                  favorited={favorite.favorited}
                  onChange={favorite.change}
                  disabled={saving || busy || readOnly}
                />
              </DialogForm>
            )}
          </DialogContent>
          <DialogActions>
            {!destination && (
              <Button
                data-testid="delete-tag"
                variant="destructive"
                disabled={saving || busy || readOnly}
                sx={{ mr: "auto" }}
                onClick={() => {
                  setPhase("delete");
                  void deleteImpact().catch(pushError);
                }}
              >
                Delete Tag…
              </Button>
            )}
            <Button data-testid="cancel" disabled={saving} onClick={close}>
              Cancel
            </Button>
            {destination ? (
              // A separate button, so focus on Save does not move to Merge
              // and Return does not confirm.
              <Button
                key="merge"
                data-testid="merge"
                disabled={
                  saving || busy || readOnly || destinationBusy || !impact
                }
                onClick={() => void confirmMerge()}
              >
                Merge
              </Button>
            ) : (
              <Button
                key="rename"
                variant="primary"
                data-testid="rename"
                type="submit"
                disabled={saving || busy || readOnly || !name.trim()}
              >
                Save
              </Button>
            )}
          </DialogActions>
        </form>
      </Sheet>
    </>
  );
}
