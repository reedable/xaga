import { onArticleMoved } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import { Tab, Typography } from "@mui/material";
import { TabList, TabContext, TabPanel } from "@mui/lab";
import { useEffect, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { subscribe } from "../../hooks/useEvents";
import type { Annotation, Entry } from "../../types";
import { RelatedEntityList } from "./RelatedEntityList";
import { TopicMembership } from "./TopicMembership";
import { EntityTags } from "./EntityTags";
import css from "./Inspector.module.css";

export type InspectorView = "related" | "topics" | "tags";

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

  const [lookup, setLookup] = useState<{
    targetKey: string;
    entity: Entry | Annotation | null;
    inTrash?: boolean;
  } | null>(null);

  useEffect(() => {
    const controller = new AbortController();

    let revision = 0;
    const refresh = async () => {
      const request = ++revision;
      try {
        const result =
          annotationId === undefined
            ? await platform
                .readEntry(controller.signal, entryId)
                .then((entry) => ({
                  entity: entry,
                  inTrash: entry?.isTrashed,
                }))
            : await platform
                .readArticleScope(controller.signal, entryId)
                .then((article) => ({
                  entity:
                    article.annotations.find(
                      (annotation) => annotation.id === annotationId
                    ) ?? null,
                  inTrash: article.isTrashed,
                }));
        if (!controller.signal.aborted && request === revision)
          setLookup({ targetKey, ...result });
      } catch (error) {
        if (!controller.signal.aborted && request === revision) {
          setLookup({ targetKey, entity: null });
          pushError(error);
        }
      }
    };
    const cleanups = [
      onArticleMoved((article) => {
        if (article.id !== entryId) return;
        ++revision;
        const entity =
          annotationId === undefined
            ? article
            : (article.annotations.find(
                (annotation) => annotation.id === annotationId
              ) ?? null);
        setLookup({ targetKey, entity, inTrash: article.isTrashed });
      }),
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
        </TabList>

        <TabPanel className={css.View} value="tags" tabIndex={0} keepMounted>
          {lookup?.inTrash ? (
            <Typography variant="body2">
              Restore this article to edit its tags.
            </Typography>
          ) : (
            <EntityTags
              key={targetKey}
              entryId={entryId}
              annotationId={annotationId}
            />
          )}
        </TabPanel>

        <TabPanel className={css.View} value="related" tabIndex={0} keepMounted>
          {!lookup?.inTrash && (
            <RelatedEntityList key={targetKey} entityId={entityId} />
          )}
        </TabPanel>

        <TabPanel className={css.View} value="topics" tabIndex={0} keepMounted>
          {lookup?.inTrash ? (
            <Typography variant="body2">
              Restore this article to edit its Topics.
            </Typography>
          ) : lookup?.targetKey === targetKey ? (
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
