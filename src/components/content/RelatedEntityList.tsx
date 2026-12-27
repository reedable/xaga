import { List, ListItem, ListItemButton, ListItemText } from "@mui/material";
import { useCallback, useEffect, useState } from "react";
import { RELATED_THRESHOLD } from "../../consts";
import useAbortController from "../../hooks/useAbortController";
import { useEvents } from "../../hooks/useEvents";
import useRelatedEntities from "../../hooks/useRelatedEntities";
import useRouter from "../../hooks/useRouter";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import { useIndexReadErrors } from "../../hooks/useIndexReadErrors";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";
import {
  isPartialAnnotation,
  type Ranked,
  type ManagedEntity,
} from "../../types";
import cx from "../../utils/cx";
import { displayTitle } from "../../text/displayText";
import { abortable, decorate, retriable } from "../../utils/Decorator";
import Logger from "../../utils/Logger";
import EntityStatus from "../EntityStatus";
import Quotes from "../Quotes";
import css from "./RelatedEntityList.module.css";

interface RelatedEntityListProps {
  className?: string;
  entityId: ManagedEntity["id"];
  refreshOnEmbeddingChange?: boolean;
}

export function RelatedEntityList({
  className,
  entityId,
  refreshOnEmbeddingChange = false,
}: RelatedEntityListProps) {
  const indexReady = useIndexStatus()?.state === "ready";
  const problem = useIndexProblem("vectors");
  const reportError = useIndexReadErrors();
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const { selectEntity } = useRouter();
  const [abort, abortControllerRef] = useAbortController();
  const { queryByEntity } = useRelatedEntities(abortControllerRef);
  const [embeddedEntities, setEmbeddedEntities] = useState<
    Ranked<ManagedEntity>[]
  >([]);
  const {
    onUnreadChanged,
    onBookmarkChanged,
    onAnnotationChanged,
    onAnnotationReplaced,
    onEmbeddingsChanged,
  } = useEvents();

  const requestRelatedEntities = useCallback(
    async (id: string) => {
      const signal = abortControllerRef.current.signal;
      const retriable_queryByEntity = decorate(async () => {
        signal.throwIfAborted();
        const results = await queryByEntity(
          id,
          "all",
          RELATED_THRESHOLD,
          1,
          12
        );
        if (!results) throw new Error("query failed");
        return results;
      })
        .with(retriable, {
          delay: 400,
          attempts: 6,
          logger: Logger.getLogger("retriable_queryByEntity"),
        })
        .with(abortable, { signal });

      try {
        const results = await retriable_queryByEntity();
        if (signal.aborted) return;
        setEmbeddedEntities(results);
        setFailed(false);
      } catch (error) {
        if (signal.aborted) return;
        setFailed(true);
        reportError(error);
      }
    },
    [abortControllerRef, queryByEntity, reportError]
  );

  const handleSelectEntity = useCallback(
    (entity: ManagedEntity) => selectEntity(entity),
    [selectEntity]
  );

  useEffect(() => {
    if (!indexReady) return;
    let active = true;
    const refresh = () => {
      if (!active) return;
      abort();
      void requestRelatedEntities(entityId);
    };
    refresh();
    const unsubscribe = refreshOnEmbeddingChange
      ? onEmbeddingsChanged(refresh)
      : undefined;

    return () => {
      active = false;
      unsubscribe?.();
      abort();
    };
  }, [
    abort,
    requestRelatedEntities,
    entityId,
    indexReady,
    // An index that has since been completed can hold more related items.
    problem,
    attempt,
    onEmbeddingsChanged,
    refreshOnEmbeddingChange,
  ]);

  useEffect(() => {
    return onUnreadChanged((entries) => {
      const changes = new Map(entries.map((entry) => [entry.id, entry]));
      setEmbeddedEntities((prev) =>
        prev.map((entity) => {
          const entry = changes.get(entity.id);
          return entry ? { ...entity, ...entry } : entity;
        })
      );
    });
  }, [onUnreadChanged]);

  useEffect(() => {
    return onBookmarkChanged((entry) => {
      setEmbeddedEntities((prev) =>
        prev.map((p) => (p.id === entry.id ? { ...p, ...entry } : p))
      );
    });
  }, [onBookmarkChanged]);

  useEffect(() => {
    return onAnnotationChanged((entity) => {
      setEmbeddedEntities((prev) =>
        prev.map((p) =>
          p.id === entity.id ? { ...p, color: entity.color } : p
        )
      );
    });
  }, [onAnnotationChanged]);

  useEffect(() => {
    return onAnnotationReplaced(({ oldId, entity }) => {
      setEmbeddedEntities((prev) =>
        prev.map((value) =>
          value.id === oldId ? { ...value, ...entity } : value
        )
      );
    });
  }, [onAnnotationReplaced]);

  if (problem && problem !== "incomplete")
    return <IndexNotice problem={problem} />;
  if (!indexReady || (!problem && !failed && embeddedEntities.length === 0))
    return null;

  return (
    <div className={cx(className, css.RelatedEntityList)}>
      {problem && <IndexNotice problem={problem} />}
      {failed && (
        <ReadErrorNotice
          subject="related items"
          onRetry={() => setAttempt((value) => value + 1)}
        />
      )}
      <List className={css.List}>
        {embeddedEntities.map((entity) => (
          <ListItem key={entity.id} className={css.ListEntity} disablePadding>
            <ListItemButton
              className={css.ListItemButton}
              onClick={() => handleSelectEntity(entity)}
            >
              <ListItemText
                primary={
                  <Quotes
                    quoted={isPartialAnnotation(entity)}
                    color={
                      isPartialAnnotation(entity) ? entity.color : undefined
                    }
                  >
                    {displayTitle(entity)}
                  </Quotes>
                }
                secondary={<EntityStatus entity={entity} />}
                slotProps={{
                  primary: { className: css.Primary },
                  secondary: { className: css.Secondary },
                }}
              />
            </ListItemButton>
          </ListItem>
        ))}
      </List>
    </div>
  );
}
