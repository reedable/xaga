import { waitForCommentWrites } from "./useCommentEditor";
import { onDocumentConflict } from "../../events/documentConflict";
import { Tab, Typography } from "@mui/material";
import { TabList, TabContext, TabPanel } from "@mui/lab";
import { useEffect, useRef, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { v4 as uuidv4 } from "uuid";
import { subscribe } from "../../hooks/useEvents";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { ColorSwatches } from "./ColorSwatches";
import type { Annotation, Entry } from "../../types";
import { RelatedEntityList } from "./RelatedEntityList";
import { TopicMembership } from "./TopicMembership";
import { InspectorComment } from "./InspectorComment";
import { EntityTags } from "./EntityTags";
import css from "./Inspector.module.css";

export type InspectorView = "related" | "topics" | "tags" | "color" | "comment";

export type InspectorTarget = { entryId: string; annotationId?: string };

export function Inspector({
  target,
  view,
  onViewChange,
  showHeading = true,
}: {
  target: InspectorTarget;
  view: InspectorView;
  onViewChange: (view: InspectorView) => void;
  showHeading?: boolean;
}) {
  const { entryId, annotationId } = target;
  const entityId = annotationId ?? entryId;
  const targetKey = JSON.stringify([entryId, annotationId]);
  const label = annotationId !== undefined ? "Annotation" : "Article";
  const platform = usePlatform();
  const { pushError } = useErrorSink();

  const readOnly = useLibraryReadOnly();
  const pending = useRef(false);
  const [busy, setBusy] = useState(false);
  const [pendingRemoval, setPendingRemoval] = useState<string | null>(null);

  const [lookup, setLookup] = useState<{
    targetKey: string;
    entity: Entry | Annotation | null;
  } | null>(null);

  useEffect(() => {
    const controller = new AbortController();

    let revision = 0;
    const readTarget = () =>
      annotationId !== undefined
        ? platform
            .readArticleScope(controller.signal, entryId)
            .then(
              (article) =>
                article.annotations.find(
                  (annotation) => annotation.id === annotationId
                ) ?? null
            )
        : platform.readEntry(controller.signal, entryId);

    const refresh = async () => {
      const request = ++revision;
      try {
        const entity = await readTarget();
        if (!controller.signal.aborted && request === revision)
          setLookup({ targetKey, entity });
      } catch (error) {
        if (!controller.signal.aborted && request === revision) {
          setLookup({ targetKey, entity: null });
          pushError(error);
        }
      }
    };
    const cleanups = [
      onDocumentConflict(({ kind, id }) => {
        if (kind === "entry" && id === entryId) void refresh();
      }),
      subscribe(() =>
        platform.onBookmarkChanged((entry) => {
          if (
            annotationId === undefined &&
            entry.id === entryId &&
            !controller.signal.aborted
          ) {
            ++revision;
            setLookup({ targetKey, entity: entry });
          }
        })
      ),
      subscribe(() =>
        platform.onAnnotationChanged((entity) => {
          if (entity.id === annotationId) void refresh();
        })
      ),
    ];
    void refresh();
    return () => {
      controller.abort();
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [entryId, annotationId, targetKey, platform, pushError]);

  const entity = lookup?.targetKey === targetKey ? lookup.entity : null;
  const changeColor = async (color: string | null) => {
    if (!entity || readOnly || pending.current) return;
    pending.current = true;
    setBusy(true);
    try {
      const signal = new AbortController().signal;
      let saved: Entry | Annotation | null;
      if (annotationId !== undefined) {
        if (color === entity.color) return;
        await waitForCommentWrites(platform, entryId);
        // Read the passage before replacing its identity. The writer carries its saved comment.
        const article = await platform.readArticleScope(signal, entryId);
        const annotation = article.annotations.find(
          (item) => item.id === annotationId
        );
        if (!annotation) throw new Error("Annotation couldn’t be loaded.");
        if (color === null) {
          await platform.removeAnnotation(signal, annotation);
          saved = null;
        } else {
          const id = uuidv4();
          const updated = await platform.replaceAnnotation(
            signal,
            annotationId,
            { ...annotation, id, color },
            true
          );
          saved = updated.annotations.find((item) => item.id === id) ?? null;
        }
      } else {
        const result =
          color === null
            ? await platform.removeBookmark(signal, entryId)
            : await platform.addBookmark(signal, entryId, color);
        saved = result.entry;
        setPendingRemoval(
          !result.indexUpdated && color === null ? entryId : null
        );
      }
      setLookup((current) =>
        current?.targetKey === targetKey
          ? { targetKey, entity: saved }
          : current
      );
    } catch (error) {
      pushError(error);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };

  return (
    <div className={css.Inspector}>
      {showHeading && (
        <Typography
          className={css.Target}
          component="h2"
          color="text.secondary"
          variant="overline"
        >
          {label} details
        </Typography>
      )}

      <TabContext value={view}>
        <TabList
          onChange={(_, value: InspectorView) => onViewChange(value)}
          aria-label={`${label} details views`}
          variant="fullWidth"
          selectionFollowsFocus
          sx={(theme) => ({
            "& .MuiTabs-indicator": {
              transition: "none",
              "@media (prefers-reduced-motion: no-preference)": {
                transition: theme.transitions.create(),
              },
            },
          })}
        >
          <Tab
            data-testid="inspector-related"
            disableRipple
            value="related"
            label="Related"
          />
          <Tab
            data-testid="inspector-topics"
            disableRipple
            value="topics"
            label="Topics"
          />

          <Tab
            data-testid="inspector-tags"
            disableRipple
            value="tags"
            label="Tags"
          />
          <Tab
            data-testid="inspector-color"
            disableRipple
            value="color"
            label="Color"
          />
          <Tab
            data-testid="inspector-comment"
            disableRipple
            value="comment"
            label="Comment"
          />
        </TabList>

        <TabPanel className={css.View} value="color" tabIndex={0} keepMounted>
          <div
            className={css.Color}
            data-testid="inspector-palette"
            role="group"
            aria-label={`${label} color`}
            aria-busy={busy}
          >
            <ColorSwatches
              key={targetKey}
              color={entity?.color ?? null}
              disabled={!entity || readOnly || busy}
              allowRemove={
                annotationId === undefined && pendingRemoval === entryId
              }
              onChange={(color) => void changeColor(color)}
            />
          </div>
        </TabPanel>

        <TabPanel className={css.View} value="comment" tabIndex={0}>
          <div className={css.Comment}>
            <InspectorComment
              key={targetKey}
              entryId={entryId}
              annotationId={annotationId}
              readOnly={readOnly}
            />
          </div>
        </TabPanel>

        <TabPanel className={css.View} value="tags" tabIndex={0} keepMounted>
          <EntityTags
            key={targetKey}
            entryId={entryId}
            annotationId={annotationId}
          />
        </TabPanel>

        <TabPanel className={css.View} value="related" tabIndex={0} keepMounted>
          <RelatedEntityList key={targetKey} entityId={entityId} />
        </TabPanel>

        <TabPanel className={css.View} value="topics" tabIndex={0} keepMounted>
          {lookup?.targetKey === targetKey ? (
            lookup.entity ? (
              <TopicMembership key={targetKey} entity={lookup.entity} />
            ) : (
              <Typography role="alert" variant="body2">
                {label} topics couldn’t be loaded.
              </Typography>
            )
          ) : (
            <Typography role="status" variant="body2">
              Loading {label.toLowerCase()} topics…
            </Typography>
          )}
        </TabPanel>
      </TabContext>
    </div>
  );
}
