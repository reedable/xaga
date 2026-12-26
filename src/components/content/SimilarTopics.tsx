import {
  List,
  ListItem,
  ListItemButton,
  ListItemText,
  Typography,
} from "@mui/material";
import { useEffect, useState } from "react";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import {
  isIndexStatusError,
  useIndexReadErrors,
} from "../../hooks/useIndexReadErrors";
import { useEvents } from "../../hooks/useEvents";
import { usePlatform } from "../../platform/Platform";
import type { Topic } from "../../types";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";

type TopicMatch = Pick<Topic, "id" | "title">;
type Result = TopicMatch[] | "loading" | "unavailable";

export function SimilarTopics({
  entityId,
  refreshOnEmbeddingChange,
  onSelect,
}: {
  entityId: string;
  refreshOnEmbeddingChange: boolean;
  onSelect: (id: string) => void;
}) {
  const platform = usePlatform();
  const index = useIndexStatus()?.state;
  const { onEmbeddingsChanged } = useEvents();
  const problem = useIndexProblem("vectors");
  const reportError = useIndexReadErrors();
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<Result>("loading");

  useEffect(() => {
    if (index !== "ready") return;
    let active = true;
    let controller: AbortController;
    const refresh = async () => {
      if (!active) return;
      controller?.abort();
      controller = new AbortController();
      const { signal } = controller;
      try {
        const topics = await platform.listSimilarTopics(signal, entityId);
        if (signal.aborted) return;
        setResult(topics ?? "unavailable");
        setFailed(false);
      } catch (error) {
        if (signal.aborted) return;
        if (isIndexStatusError(error)) return;
        setFailed(true);
        reportError(error);
      }
    };
    void refresh();
    const unsubscribe = refreshOnEmbeddingChange
      ? onEmbeddingsChanged(refresh)
      : undefined;
    return () => {
      active = false;
      unsubscribe?.();
      controller.abort();
    };
  }, [
    entityId,
    onEmbeddingsChanged,
    platform,
    reportError,
    refreshOnEmbeddingChange,
    index,
    // An index that has since been completed can hold more Topics.
    problem,
    attempt,
  ]);

  if (problem && problem !== "incomplete")
    return <IndexNotice problem={problem} />;
  const state = index === "off" ? "unavailable" : result;
  const notices = (
    <>
      {problem && <IndexNotice problem={problem} />}
      {failed && (
        <ReadErrorNotice
          subject="similar Topics"
          onRetry={() => setAttempt((value) => value + 1)}
        />
      )}
    </>
  );

  if (Array.isArray(state) && state.length > 0) {
    return (
      <>
        {notices}
        <List aria-label="Similar Topics">
          {state.map(({ id, title }) => (
            <ListItem key={id} disablePadding>
              <ListItemButton component="button" onClick={() => onSelect(id)}>
                <ListItemText
                  primary={title}
                  slotProps={{ primary: { variant: "body2" } }}
                />
              </ListItemButton>
            </ListItem>
          ))}
        </List>
      </>
    );
  }
  if (failed) return notices;

  const message =
    state === "loading"
      ? "Loading similar Topics…"
      : state === "unavailable"
        ? "Similar Topics are unavailable."
        : "No similar Topics.";
  return (
    <>
      {notices}
      <Typography role="status" variant="body2" sx={{ p: 2 }}>
        {message}
      </Typography>
    </>
  );
}
