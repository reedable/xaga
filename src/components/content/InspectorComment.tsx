import { onCommentSaved } from "../../events/commentSaved";
import { onDocumentConflict } from "../../events/documentConflict";
import { TextField, Typography } from "@mui/material";
import { useEffect, useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { subscribe } from "../../hooks/useEvents";
import { usePlatform } from "../../platform/Platform";
import type { Article } from "../../types";
import { useCommentEditor, waitForCommentWrites } from "./useCommentEditor";

export function InspectorComment({
  entryId,
  annotationId,
  readOnly,
}: {
  entryId: string;
  annotationId?: string;
  readOnly: boolean;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [article, setArticle] = useState<Article | null>();
  const annotation = article?.annotations.find(({ id }) => id === annotationId);
  const available = !!article && (annotationId === undefined || !!annotation);
  const editor = useCommentEditor(
    available ? entryId : undefined,
    annotationId,
    (annotationId === undefined ? article?.note : annotation?.content) ?? "",
    readOnly,
    setArticle
  );

  useEffect(() => {
    const controller = new AbortController();
    let revision = 0;
    const refresh = async () => {
      const request = ++revision;
      try {
        await waitForCommentWrites(platform, entryId);
        if (controller.signal.aborted || request !== revision) return;
        const result = await platform.readArticleScope(
          controller.signal,
          entryId
        );
        if (!controller.signal.aborted && request === revision)
          setArticle(result);
      } catch (error) {
        if (!controller.signal.aborted && request === revision) {
          setArticle(null);
          pushError(error);
        }
      }
    };
    const cleanups =
      annotationId === undefined
        ? []
        : [
            subscribe(() =>
              platform.onAnnotationChanged(({ id }) => {
                if (id === annotationId) void refresh();
              })
            ),
            subscribe(() =>
              platform.onAnnotationRemoved((id) => {
                if (id === annotationId) void refresh();
              })
            ),
            subscribe(() =>
              platform.onAnnotationReplaced(({ oldId }) => {
                if (oldId === annotationId) void refresh();
              })
            ),
          ];
    cleanups.push(
      onCommentSaved((saved, savedAnnotationId) => {
        if (saved.id !== entryId || savedAnnotationId !== annotationId) return;
        ++revision;
        setArticle(saved);
      })
    );
    cleanups.push(
      onDocumentConflict(({ kind, id }) => {
        if (kind === "entry" && id === entryId) void refresh();
      })
    );
    void refresh();
    return () => {
      controller.abort();
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [annotationId, entryId, platform, pushError]);

  if (!available)
    return article === undefined ? (
      <Typography role="status">Loading comment…</Typography>
    ) : (
      <Typography role="alert">Comment unavailable.</Typography>
    );
  return (
    <TextField
      {...editor.field}
      name="inspector-comment"
      label="Comment"
      multiline
      minRows={2}
      fullWidth
      slotProps={{ input: { readOnly } }}
    />
  );
}
