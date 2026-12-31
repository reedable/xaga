import { onArticleMoved } from "../../events/trash";
import { onDocumentConflict } from "../../events/documentConflict";
import { Typography } from "@mui/material";
import { useEffect, useId, useState } from "react";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import SegmentedControl from "../SegmentedControl";
import { RelatedEntityList } from "./RelatedEntityList";
import { SimilarTopics } from "./SimilarTopics";
import { EntityTags } from "./EntityTags";
import css from "./Inspector.module.css";

export type InspectorView = "related" | "topics" | "tags";

const VIEWS = [
  { value: "related", label: "Related", testId: "inspector-related" },
  { value: "topics", label: "Topics", testId: "inspector-topics" },
  { value: "tags", label: "Tags", testId: "inspector-tags" },
] as const;

export type InspectorTarget = { entryId: string; annotationId?: string };

export function Inspector({
  target,
  view,
  onViewChange,
  onSelectTopic,
  onShowTags,
  showHeading = true,
}: {
  target: InspectorTarget;
  view: InspectorView;
  onViewChange: (view: InspectorView) => void;
  onSelectTopic: (id: string) => void;
  onShowTags?: () => void;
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

  const isArticle = annotationId === undefined;
  const refreshOnEmbeddingChange = isArticle && !!inTrash;
  const similarityKey = JSON.stringify([targetKey, refreshOnEmbeddingChange]);

  const id = useId();
  const tabId = (tab: InspectorView) => `${id}-tab-${tab}`;
  const panelId = (tab: InspectorView) => `${id}-panel-${tab}`;
  // Every panel stays mounted, so its content is ready when its tab is chosen.
  const panel = (tab: InspectorView) => ({
    role: "tabpanel",
    id: panelId(tab),
    "aria-labelledby": tabId(tab),
    className: css.View,
    hidden: view !== tab,
    tabIndex: 0,
  });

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

      <div className={css.Views}>
        <SegmentedControl<InspectorView>
          label={`${label} details views`}
          size="compact"
          options={VIEWS}
          value={view}
          onChange={onViewChange}
          tabs={{ tabId, panelId }}
        />
      </div>

      <div {...panel("tags")}>
        {inTrash && !isArticle ? (
          <Typography variant="body2">
            Restore this article to edit its tags.
          </Typography>
        ) : (
          <EntityTags
            key={targetKey}
            entryId={entryId}
            annotationId={annotationId}
            onShowTags={onShowTags}
            readOnly={
              isArticle && (lookup?.targetKey !== targetKey || !!inTrash)
            }
          />
        )}
      </div>

      <div {...panel("topics")}>
        {(isArticle || !inTrash) && (
          <SimilarTopics
            key={similarityKey}
            entityId={entityId}
            refreshOnEmbeddingChange={refreshOnEmbeddingChange}
            onSelect={onSelectTopic}
          />
        )}
      </div>

      <div {...panel("related")}>
        {(isArticle || !inTrash) && (
          <RelatedEntityList
            key={similarityKey}
            entityId={entityId}
            refreshOnEmbeddingChange={refreshOnEmbeddingChange}
          />
        )}
      </div>
    </div>
  );
}
