import { LITERAL_INPUT } from "../../utils/literalInput";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import {
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  TextField,
} from "@mui/material";
import { Alert } from "../controls/Alert";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { DialogForm, FormRow, FormText } from "../controls/DialogForm";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  useRef,
  type SubmitEvent,
} from "react";
import ShortcutDestination, {
  shortcutSaveError,
  useShortcutSelection,
} from "./ShortcutDestination";
import { errorMessage } from "../../platform/errors";
import DeleteAlert from "./DeleteAlert";
import type { AddedFeed, Entry, Feed } from "../../types";
import Dropdown from "../Dropdown";

type EditFeedDialogProps = {
  open: boolean;
  feed: Feed | null;
  onClose: () => void;
  onAdd: (url: string, savedId?: string) => Promise<AddedFeed>;
  onUpdateSettings: (
    id: string,
    title: string,
    articleView: Feed["articleView"]
  ) => Promise<Feed>;
  onSaved: (feed: Feed, added: boolean, entries?: Entry[]) => Promise<void>;
  onDelete: (feed: Feed) => Promise<void>;
};

export default function EditFeedDialog({
  open,
  feed,
  onClose,
  onAdd,
  onUpdateSettings,
  onSaved,
  onDelete,
}: EditFeedDialogProps) {
  const readOnly = useLibraryReadOnly();
  const { pushError } = useErrorSink();
  const shortcut = useShortcutSelection(
    feed ? { type: "feed", id: feed.id } : undefined
  );
  const resetShortcut = shortcut.reset;
  const inFlight = useRef(false);
  const saved = useRef<Feed | null>(null);
  const addedEntries = useRef<Entry[]>(undefined);
  const [saveError, setSaveError] = useState<string>();
  const [refreshId, setRefreshId] = useState<string>();
  const [entitySaved, setEntitySaved] = useState(false);
  const [feedAdded, setFeedAdded] = useState(false);

  const [title, setTitle] = useState("");
  const [url, setUrl] = useState("");
  const [articleView, setArticleView] = useState<Feed["articleView"]>();
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);

  const isAdding = feed === null;

  const wasOpen = useRef(false);
  useEffect(() => {
    if (open && !wasOpen.current) {
      saved.current = null;
      addedEntries.current = undefined;
      setRefreshId(undefined);
      setSaveError(undefined);
      setEntitySaved(false);
      setFeedAdded(false);
      resetShortcut();
      setTitle(feed?.title ?? "");
      setUrl(feed?.url ?? "");
      setArticleView(feed?.articleView);
    }
    wasOpen.current = open;
  }, [open, feed, resetShortcut]);

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (readOnly || inFlight.current || deleting) return;
    if (isAdding ? !url.trim() : !title.trim()) return;
    inFlight.current = true;
    setSaving(true);
    setSaveError(undefined);

    try {
      let result = saved.current ?? feed;
      if (!result) {
        try {
          const added = await onAdd(url.trim(), refreshId);
          result = added.feed;
          saved.current = result;
          addedEntries.current = added.entries;
          setFeedAdded(true);
          setRefreshId(undefined);
        } catch (error) {
          if (
            typeof error === "object" &&
            error &&
            "savedFeedId" in error &&
            typeof error.savedFeedId === "string"
          ) {
            setRefreshId(error.savedFeedId);
            throw {
              code: "feed:saved-refresh",
              message:
                "The Feed was saved, but its articles couldn't be refreshed. Retry to refresh it.",
              detail: "",
            };
          }
          throw error;
        }
      }

      if (
        !entitySaved &&
        ((title.trim() && title.trim() !== result.title) ||
          articleView !== result.articleView)
      ) {
        try {
          result = await onUpdateSettings(
            result.id,
            title.trim() || result.title,
            articleView
          );
          saved.current = result;
        } catch (cause) {
          if (isAdding)
            throw {
              code: "app:error",
              message:
                "The Feed was added, but its settings couldn’t be saved. Retry to save the settings.",
              detail: "",
            };
          throw cause;
        }
      }
      setEntitySaved(true);
      try {
        await shortcut.save({ type: "feed", id: result.id });
      } catch (cause) {
        throw shortcutSaveError("Feed", cause);
      }
      await onSaved(result, isAdding, addedEntries.current);
      onClose();
    } catch (error) {
      setSaveError(errorMessage(error));
      pushError(error);
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  const handleDelete = useCallback(async () => {
    if (!feed || readOnly) return;
    setDeleting(true);

    try {
      await onDelete(feed);
      setConfirmingDelete(false);
      onClose();
    } catch (error) {
      pushError(error);
    } finally {
      setDeleting(false);
    }
  }, [feed, onClose, onDelete, readOnly, pushError]);

  const busy = useMemo(() => saving || deleting, [deleting, saving]);

  const canSubmit = useMemo(
    () => (isAdding ? url.trim().length > 0 : title.trim().length > 0),
    [isAdding, title, url]
  );

  return (
    <>
      {feed && confirmingDelete && (
        <DeleteAlert
          open
          kind="Feed"
          name={feed.title}
          busy={deleting}
          disabled={readOnly}
          onCancel={() => setConfirmingDelete(false)}
          onDelete={() => void handleDelete()}
        />
      )}
      <Sheet
        kind="editor"
        open={open}
        onClose={() => {
          if (!inFlight.current && !deleting) onClose();
        }}
      >
        <form onSubmit={handleSubmit}>
          <DialogTitle>{isAdding ? "Add Feed" : "Edit Feed"}</DialogTitle>

          <DialogContent>
            <DialogForm>
              {readOnly && (
                <p role="status">
                  This library is read-only. Changes are unavailable.
                </p>
              )}

              {isAdding ? (
                <>
                  <FormRow label="URL">
                    {({ id }) => (
                      <TextField
                        id={id}
                        data-testid="feed-url"
                        disabled={
                          busy ||
                          readOnly ||
                          refreshId !== undefined ||
                          feedAdded
                        }
                        value={url}
                        onChange={(e) => setUrl(e.target.value)}
                        required
                        autoFocus
                        fullWidth
                        placeholder="https://example.com/feed.xml"
                        slotProps={{ htmlInput: LITERAL_INPUT }}
                      />
                    )}
                  </FormRow>

                  <FormRow label="Name">
                    {({ id }) => (
                      <TextField
                        id={id}
                        placeholder="Optional"
                        data-testid="collection-name"
                        disabled={busy || readOnly || entitySaved}
                        value={title}
                        onChange={(e) => setTitle(e.target.value)}
                        fullWidth
                      />
                    )}
                  </FormRow>
                </>
              ) : (
                <>
                  <FormRow label="Name">
                    {({ id }) => (
                      <TextField
                        id={id}
                        disabled={busy || readOnly || entitySaved}
                        value={title}
                        onChange={(e) => setTitle(e.target.value)}
                        required
                        autoFocus
                        fullWidth
                      />
                    )}
                  </FormRow>

                  <FormRow label="URL">
                    {({ id }) => (
                      <TextField
                        id={id}
                        data-testid="feed-url"
                        value={url}
                        fullWidth
                        disabled
                        slotProps={{ input: { readOnly: true } }}
                      />
                    )}
                  </FormRow>

                  {feed.summary && (
                    <FormRow label="Description">
                      {(ids) => <FormText {...ids}>{feed.summary}</FormText>}
                    </FormRow>
                  )}
                </>
              )}

              {saveError && <Alert severity="error">{saveError}</Alert>}
              <FormRow label="Default article view">
                {({ labelId }) => (
                  <Dropdown
                    name="feed-article-view"
                    data-testid="feed-article-view"
                    labelId={labelId}
                    value={articleView ?? ""}
                    displayEmpty
                    onChange={(event) => {
                      const value = event.target.value;
                      setArticleView(
                        value === "summary" || value === "reader"
                          ? value
                          : undefined
                      );
                    }}
                    disabled={busy || readOnly || entitySaved}
                  >
                    <MenuItem value="">Use Global Default</MenuItem>
                    <MenuItem value="summary">Summary</MenuItem>
                    <MenuItem value="reader">Reader</MenuItem>
                  </Dropdown>
                )}
              </FormRow>
              <ShortcutDestination
                value={shortcut.value}
                favorited={shortcut.favorited}
                onChange={shortcut.change}
                disabled={busy || readOnly}
              />
            </DialogForm>
          </DialogContent>

          <DialogActions>
            {!isAdding && feed && (
              <Button
                data-testid="delete"
                onClick={() => setConfirmingDelete(true)}
                variant="destructive"
                disabled={busy || readOnly}
                sx={{ mr: "auto" }}
              >
                Delete Feed…
              </Button>
            )}

            <Button data-testid="cancel" onClick={onClose} disabled={busy}>
              Cancel
            </Button>

            <Button
              data-testid={feed ? "save" : "add"}
              type="submit"
              variant="primary"
              disabled={!canSubmit || busy || readOnly}
            >
              {isAdding ? "Add" : "Save"}
            </Button>
          </DialogActions>
        </form>
      </Sheet>
    </>
  );
}
