import { usePlatform } from "../../platform/Platform";
import { errorCode } from "../../platform/errors";
import SmartFolderImpact from "../SmartFolderImpact";
import type { SmartFolder } from "../../smartFolders";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { DialogActions, DialogContent, DialogTitle } from "@mui/material";
import { Alert } from "../controls/Alert";
import { Sheet } from "../controls/Sheet";
import { AlertDialog } from "../controls/AlertDialog";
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
import { shortcutSaveError, useShortcutSelection } from "./ShortcutDestination";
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
  const shortcut = useShortcutSelection(
    topic ? { type: "topic", id: topic.id } : undefined
  );
  const resetShortcut = shortcut.reset;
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
      resetShortcut();
      resetForm({
        title: topic?.title ?? initialTitle,
        summary: topic?.summary,
        threshold: topic?.threshold,
      });
    }
    wasOpen.current = open;
  }, [open, topic, initialTitle, resetForm, resetShortcut]);

  async function saveDraft(draft: TopicFormValues) {
    const saved =
      savedTopic.current ??
      (await onSave(draft.title, draft.summary, draft.threshold));
    if (!saved) return;
    savedTopic.current = saved;
    setEntitySaved(true);
    try {
      await shortcut.save({ type: "topic", id: saved.id });
    } catch (cause) {
      throw shortcutSaveError("Topic", cause);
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

  // With affected folders, the first click warns and the confirmation deletes.
  const remove = useCallback(
    async (shown?: SmartFolder[]) => {
      if (!topic || readOnly) return;
      setDeleting(true);

      try {
        const current = await platform.listSmartFoldersReferencing({
          topicId: topic.id,
        });
        if (!shown && current.length) {
          setAffected(current);
          return;
        }
        await onDelete(
          topic,
          (shown ?? current).map((folder) => folder.id)
        );
        setAffected(undefined);
        onClose();
      } catch (error) {
        if (errorCode(error) === "smart-folder:impact-changed") {
          setAffected(
            await platform.listSmartFoldersReferencing({ topicId: topic.id })
          );
        }
        pushError(error);
      } finally {
        setDeleting(false);
      }
    },
    [onClose, onDelete, topic, readOnly, pushError, platform]
  );

  return (
    <>
      <AlertDialog
        open={!!affected}
        onClose={() => !deleting && setAffected(undefined)}
        aria-labelledby="delete-topic-title"
      >
        <DialogTitle id="delete-topic-title">Delete Topic?</DialogTitle>
        <DialogContent>
          “{topic?.title}” will be deleted. The articles and annotations in it
          will remain.
          <SmartFolderImpact folders={affected ?? []} />
        </DialogContent>
        <DialogActions>
          <Button
            data-testid="cancel"
            autoFocus
            disabled={deleting}
            onClick={() => setAffected(undefined)}
          >
            Cancel
          </Button>
          <Button
            data-testid="confirm-delete-topic"
            variant="destructive"
            disabled={deleting || readOnly}
            onClick={() => void remove(affected)}
          >
            Delete
          </Button>
        </DialogActions>
      </AlertDialog>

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
                shortcut={shortcut}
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
                onClick={() => void remove()}
                variant="destructive"
                disabled={busy || readOnly}
                sx={{ mr: "auto" }}
              >
                Delete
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
