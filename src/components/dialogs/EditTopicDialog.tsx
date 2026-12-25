import { usePlatform } from "../../platform/Platform";
import { errorCode } from "../../platform/errors";
import SmartFolderImpact from "../SmartFolderImpact";
import type { SmartFolder } from "../../smartFolders";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { Alert } from "../controls/Alert";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { DialogForm } from "../controls/DialogForm";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type SubmitEvent,
} from "react";
import { errorMessage } from "../../platform/errors";
import type { Topic } from "../../types";
import { useTopicCreationCheck } from "../../hooks/useTopicCreationCheck";
import { favoriteSaveError, useFavoriteSelection } from "./FavoriteDestination";
import DeleteAlert from "./DeleteAlert";
import SimilarTopicsDialog from "./SimilarTopicsDialog";
import {
  TopicFormFields,
  useTopicForm,
  type TopicFormValues,
} from "./TopicFormFields";

type EditTopicDialogProps = {
  open: boolean;
  topic: Topic | null;
  // Prefills the title field when adding a new topic (ignored when editing).
  initialTitle?: string;
  onClose: () => void;
  onSave: (
    title: string,
    summary: string,
    threshold: number
  ) => Promise<Topic | undefined>;
  onSaved: (topic: Topic) => Promise<void>;
  onOpenTopic: (topic: Topic) => void;
  onDelete: (topic: Topic, smartFolderIds: string[]) => Promise<void>;
};

export default function EditTopicDialog({
  open,
  topic,
  initialTitle,
  onClose,
  onSave,
  onSaved,
  onDelete,
  onOpenTopic,
}: EditTopicDialogProps) {
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const favorite = useFavoriteSelection(
    topic ? { type: "topic", id: topic.id } : undefined
  );
  const resetFavorite = favorite.reset;
  const savedTopic = useRef<Topic | undefined>(undefined);
  const [saveError, setSaveError] = useState<string>();
  const [entitySaved, setEntitySaved] = useState(false);
  const savingRef = useRef(false);

  const form = useTopicForm();
  const resetForm = form.reset;
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);

  // Initialize the form only on the closed->open transition; re-running on
  // dep changes while open would revert in-progress edits (e.g. during save).
  const wasOpen = useRef(false);

  useEffect(() => {
    if (open && !wasOpen.current) {
      savedTopic.current = undefined;
      setEntitySaved(false);
      setSaveError(undefined);
      resetFavorite();
      resetForm({
        title: topic?.title ?? initialTitle,
        summary: topic?.summary,
        threshold: topic?.threshold,
      });
    }
    wasOpen.current = open;
  }, [open, topic, initialTitle, resetForm, resetFavorite]);

  async function saveDraft(draft: TopicFormValues) {
    const saved =
      savedTopic.current ??
      (await onSave(draft.title, draft.summary, draft.threshold));
    if (!saved) return;
    savedTopic.current = saved;
    setEntitySaved(true);
    try {
      await favorite.save({ type: "topic", id: saved.id });
    } catch (cause) {
      throw favoriteSaveError("Topic", cause);
    }
    await onSaved(saved);
    onClose();
  }

  const creation = useTopicCreationCheck(
    open && !topic && !readOnly,
    saveDraft
  );
  const busy = saving || deleting || creation.busy;

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (readOnly || busy || savingRef.current || !form.values.title) return;
    if (!topic && !savedTopic.current) {
      creation.submit(form.values);
      return;
    }

    savingRef.current = true;
    setSaving(true);
    setSaveError(undefined);
    try {
      await saveDraft(form.values);
    } catch (error) {
      setSaveError(errorMessage(error));
      pushError(error);
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  }

  const platform = usePlatform();
  const [affected, setAffected] = useState<SmartFolder[]>();

  const loadAffected = useCallback(
    async (topicId: string) =>
      setAffected(await platform.listSmartFoldersReferencing({ topicId })),
    [platform]
  );

  async function confirmDelete() {
    if (!topic || readOnly) return;
    setDeleting(true);
    try {
      await loadAffected(topic.id);
    } catch (error) {
      pushError(error);
    } finally {
      setDeleting(false);
    }
  }

  async function remove() {
    if (!topic || readOnly || !affected) return;
    setDeleting(true);
    try {
      await onDelete(
        topic,
        affected.map((folder) => folder.id)
      );
      setAffected(undefined);
      onClose();
    } catch (error) {
      if (errorCode(error) === "smart-folder:impact-changed")
        await loadAffected(topic.id).catch(pushError);
      pushError(error);
    } finally {
      setDeleting(false);
    }
  }

  return (
    <>
      {topic && affected && (
        <DeleteAlert
          open
          kind="Topic"
          name={topic.title}
          busy={deleting}
          disabled={readOnly}
          onCancel={() => setAffected(undefined)}
          onDelete={() => void remove()}
        >
          <SmartFolderImpact folders={affected} />
        </DeleteAlert>
      )}

      <Sheet kind="editor" open={open} onClose={() => !busy && onClose()}>
        <form onSubmit={handleSubmit}>
          <DialogTitle>{topic ? "Edit Topic" : "Add Topic"}</DialogTitle>

          <DialogContent>
            <DialogForm>
              {creation.busy && (
                <p role="status">
                  {creation.phase === "checking"
                    ? "Checking for similar Topics…"
                    : "Saving Topic…"}
                </p>
              )}
              {readOnly && (
                <p role="status">
                  This library is read-only. Changes are unavailable.
                </p>
              )}

              {(saveError ?? creation.saveError) && (
                <Alert severity="error">
                  {saveError ?? creation.saveError}
                </Alert>
              )}
              <TopicFormFields
                form={form}
                favorite={favorite}
                entitySaved={entitySaved}
                busy={busy || readOnly}
                autoFocus
              />
            </DialogForm>
          </DialogContent>

          <DialogActions>
            {topic && (
              <Button
                data-testid="delete"
                onClick={() => void confirmDelete()}
                variant="destructive"
                disabled={busy || readOnly}
                sx={{ mr: "auto" }}
              >
                Delete Topic…
              </Button>
            )}
            <Button data-testid="cancel" onClick={onClose} disabled={busy}>
              Cancel
            </Button>
            <Button
              data-testid="save"
              type="submit"
              variant="primary"
              disabled={!form.values.title || busy || readOnly}
            >
              Save
            </Button>
          </DialogActions>
        </form>
      </Sheet>
      {open && creation.warning && (
        <SimilarTopicsDialog
          matches={creation.warning.matches}
          onDismiss={creation.dismiss}
          onConfirm={creation.confirm}
          onOpenTopic={(match) => {
            creation.dismiss();
            onClose();
            onOpenTopic(match);
          }}
        />
      )}
    </>
  );
}
