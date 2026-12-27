import { emitCommentSaved } from "../../events/commentSaved";
import { useLayoutEffect, useMemo, useReducer } from "react";
import { useErrorSink } from "../../hooks/useErrorSink";
import { usePlatform, type Platform } from "../../platform/Platform";
import type { Article } from "../../types";

const writes = new WeakMap<Platform, Map<string, Promise<boolean>>>();

export async function waitForCommentWrites(
  platform: Platform,
  entryId: string
) {
  await writes.get(platform)?.get(entryId);
}

export function useCommentEditor(
  entryId: string | undefined,
  annotationId: string | undefined,
  saved: string,
  readOnly: boolean,
  onSaved: (article: Article) => void
) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [, redraw] = useReducer((count: number) => count + 1, 0);
  const session = useMemo(
    () => ({
      draft: undefined as string | undefined,
      opening: undefined as string | undefined,
      submitted: undefined as
        | { value: string; done: Promise<boolean> }
        | undefined,
      saved: "",
      readOnly: true,
      onSaved: undefined as ((article: Article) => void) | undefined,
      active: false,
      commit() {
        const value = this.draft;
        if (
          !entryId ||
          this.readOnly ||
          value === undefined ||
          value === (this.submitted?.value ?? this.saved)
        ) {
          return this.submitted?.done ?? Promise.resolve(true);
        }
        let pending = writes.get(platform);
        if (!pending) {
          pending = new Map();
          writes.set(platform, pending);
        }
        const previous = pending.get(entryId);
        const done = Promise.resolve(previous).then(async () => {
          let success = false;
          try {
            const article = await platform.setArticleComment(
              entryId,
              annotationId,
              value || null
            );
            this.saved = value;
            if (this.active) this.onSaved?.(article);
            emitCommentSaved(article, annotationId);
            success = true;
          } catch (error) {
            pushError(error);
          } finally {
            if (this.submitted?.done === done) {
              this.submitted = undefined;
              if (this.draft === value) this.draft = undefined;
            }
            if (pending.get(entryId) === done) pending.delete(entryId);
            if (this.active) redraw();
          }
          return success;
        });
        this.submitted = { value, done };
        pending.set(entryId, done);
        return done;
      },
    }),
    [entryId, annotationId, platform, pushError]
  );

  useLayoutEffect(() => {
    session.active = true;
    return () => {
      session.active = false;
      void session.commit();
    };
  }, [session]);

  useLayoutEffect(() => {
    session.saved = saved;
  }, [saved, session]);

  useLayoutEffect(() => {
    session.readOnly = readOnly;
    session.onSaved = onSaved;
  });

  const value = session.draft ?? saved;
  return {
    value,
    commit: () => session.commit(),
    field: {
      value,
      onFocus: () => {
        session.opening = value;
      },
      onBlur: () => {
        void session.commit();
      },
      onChange: (
        event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>
      ) => {
        if (readOnly) return;
        session.draft = event.target.value;
        redraw();
      },
      onKeyDown: (event: React.KeyboardEvent) => {
        if (event.key !== "Escape" || readOnly) return;
        event.stopPropagation();
        session.draft = session.opening ?? saved;
        redraw();
      },
    },
  };
}
