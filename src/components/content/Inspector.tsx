import { onArticleMoved } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import { Tab, Typography } from "@mui/material";
import { TabList, TabContext, TabPanel } from "@mui/lab";
import { useEffect, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { RelatedEntityList } from "./RelatedEntityList";
import { EntityTags } from "./EntityTags";
import css from "./Inspector.module.css";

export type InspectorView = "related" | "tags";

export type InspectorTarget = { entryId: string; annotationId?: string };

export function Inspector({
  target,
  view,
  onViewChange,
  showHeading = true,
  inline = false,
}: {
  target: InspectorTarget;
  view: InspectorView;
  onViewChange: (view: InspectorView) => void;
  showHeading?: boolean;
  inline?: boolean;
}) {
  const { entryId, annotationId } = target;
  const entityId = annotationId ?? entryId;
  const targetKey = JSON.stringify([entryId, annotationId]);
  const label = annotationId !== undefined ? "Annotation" : "Article";
  const platform = usePlatform();
  const { pushError } = useErrorSink();

  const [lookup, setLookup] = useState<{
    targetKey: string;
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
            ? await platform.readEntry(controller.signal, entryId)
            : await platform.readArticleScope(controller.signal, entryId);
        if (!controller.signal.aborted && request === revision)
          setLookup({ targetKey, inTrash: result?.isTrashed });
      } catch (error) {
        if (!controller.signal.aborted && request === revision) {
          setLookup({ targetKey });
          pushError(error);
        }
      }
    };
    const cleanups = [
      onArticleMoved((article) => {
        if (article.id !== entryId) return;
        ++revision;
        setLookup({ targetKey, inTrash: article.isTrashed });
      }),
      onDocumentConflict(({ kind, id }) => {
        if (kind === "entry" && id === entryId) void refresh();
      }),
    ];
    void refresh();
    return () => {
      controller.abort();
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [entryId, annotationId, targetKey, platform, pushError]);

  const inTrash = lookup?.targetKey === targetKey && lookup.inTrash;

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
            data-testid="inspector-tags"
            disableRipple
            value="tags"
            label="Tags"
          />
        </TabList>

        <TabPanel className={css.View} value="tags" tabIndex={0} keepMounted>
          {inTrash && !inline ? (
            <Typography variant="body2">
              Restore this article to edit its tags.
            </Typography>
          ) : (
            <EntityTags
              key={targetKey}
              entryId={entryId}
              annotationId={annotationId}
              readOnly={
                inline && (lookup?.targetKey !== targetKey || !!inTrash)
              }
            />
          )}
        </TabPanel>

        <TabPanel className={css.View} value="related" tabIndex={0} keepMounted>
          {(inline || !inTrash) && (
            <RelatedEntityList
              key={JSON.stringify([targetKey, inline && !!inTrash])}
              entityId={entityId}
              refreshOnEmbeddingChange={inline && !!inTrash}
            />
          )}
        </TabPanel>
      </TabContext>
    </div>
  );
}
