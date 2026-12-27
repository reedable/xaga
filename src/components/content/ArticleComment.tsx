import { onCommentSaved } from "../../events/commentSaved";
import { onDocumentConflict } from "../../events/documentConflict";
import { TextField, Typography } from "@mui/material";
import { useEffect, useState } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform } from "../../platform/Platform";
import type { Article } from "../../types";
import { useCommentEditor, waitForCommentWrites } from "./useCommentEditor";

export function ArticleComment({
  entryId,
  readOnly,
}: {
  entryId: string;
  readOnly: boolean;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [article, setArticle] = useState<Article | null>();
  const editor = useCommentEditor(
    article ? entryId : undefined,
    undefined,
    article?.comment ?? "",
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
    const unsubscribe = onCommentSaved((saved, annotationId) => {
      if (saved.id !== entryId || annotationId !== undefined) return;
      ++revision;
      setArticle(saved);
    });
    const unsubscribeConflict = onDocumentConflict(({ kind, id }) => {
      if (kind === "entry" && id === entryId) void refresh();
    });
    void refresh();
    return () => {
      controller.abort();
      unsubscribe();
      unsubscribeConflict();
    };
  }, [entryId, platform, pushError]);

  if (!article)
    return article === undefined ? (
      <Typography role="status">Loading comment…</Typography>
    ) : (
      <Typography role="alert">Comment unavailable.</Typography>
    );
  return (
    <TextField
      {...editor.field}
      name="article-comment"
      placeholder="Add a comment"
      multiline
      minRows={1}
      maxRows={6}
      size="small"
      variant="standard"
      fullWidth
      slotProps={{
        input: { readOnly },
        htmlInput: { "aria-label": "Comment" },
      }}
    />
  );
}
