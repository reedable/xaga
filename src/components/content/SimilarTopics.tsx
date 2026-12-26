import {
  List,
  ListItem,
  ListItemButton,
  ListItemText,
  Typography,
} from "@mui/material";
import { useEffect, useState } from "react";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import { usePlatform } from "../../platform/Platform";
import { errorCode, isAppError } from "../../platform/errors";
import type { Topic } from "../../types";

type TopicMatch = Pick<Topic, "id" | "title">;
type Result = TopicMatch[] | "loading" | "unavailable" | "error";

const loadError =
  "Couldn't load similar Topics. Select another item, then return to try again.";

/** The index became unavailable after the request was sent. */
const unavailableCodes: ReadonlySet<string | undefined> = new Set([
  "library:indexing-disabled",
  "index:preparing",
  "index:not-built",
  "index:unavailable",
]);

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
  const { pushError } = useErrorSink();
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
      setResult("loading");
      try {
        const topics = await platform.listSimilarTopics(signal, entityId);
        if (!signal.aborted) setResult(topics ?? "unavailable");
      } catch (error) {
        if (signal.aborted) return;
        if (unavailableCodes.has(errorCode(error))) {
          setResult("unavailable");
          return;
        }
        setResult("error");
        pushError({
          ...(isAppError(error)
            ? error
            : { code: "app:error", detail: String(error) }),
          message: loadError,
        });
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
    pushError,
    refreshOnEmbeddingChange,
    index,
  ]);

  const state =
    index === undefined || index === "preparing"
      ? "loading"
      : index === "ready"
        ? result
        : "unavailable";

  if (Array.isArray(state) && state.length > 0) {
    return (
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
    );
  }

  const message =
    state === "loading"
      ? "Loading similar Topics…"
      : state === "unavailable"
        ? "Similar Topics are unavailable."
        : state === "error"
          ? loadError
          : "No similar Topics.";
  return (
    <Typography role="status" variant="body2" sx={{ p: 2 }}>
      {message}
    </Typography>
  );
}
