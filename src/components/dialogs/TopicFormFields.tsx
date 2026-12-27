/* oxlint-disable react/only-export-components -- the form hook and fields are one shared unit */
import { MinusIcon } from "../icons/MinusIcon";
import { Box, TextField } from "@mui/material";
import { FormRow } from "../controls/DialogForm";
import { IconButton } from "../controls/IconButton";
import { AddIcon } from "../icons/AddIcon";
import { useCallback, useState } from "react";
import FavoriteDestination, {
  useFavoriteSelection,
} from "./FavoriteDestination";
import { TOPIC_THRESHOLD } from "../../consts";

export interface TopicFormValues {
  title: string;
  summary: string;
  threshold: number;
}

interface TopicFormInitialValues {
  title?: string;
  summary?: string | null;
  threshold?: number | null;
}

export function useTopicForm(initial: TopicFormInitialValues = {}) {
  const [title, setTitle] = useState(initial.title ?? "");
  const [summary, setSummary] = useState(initial.summary ?? "");
  const [thresholdString, setThresholdString] = useState(
    (initial.threshold ?? TOPIC_THRESHOLD).toFixed(2)
  );

  const parseThreshold = useCallback(() => {
    const value = parseFloat(thresholdString);
    if (Number.isNaN(value)) return TOPIC_THRESHOLD;
    return Math.max(-1, Math.min(1, value));
  }, [thresholdString]);

  const reset = useCallback((values: TopicFormInitialValues = {}) => {
    setTitle(values.title ?? "");
    setSummary(values.summary ?? "");
    setThresholdString((values.threshold ?? TOPIC_THRESHOLD).toFixed(2));
  }, []);

  return {
    title,
    setTitle,
    summary,
    setSummary,
    thresholdString,
    setThresholdString,
    parseThreshold,
    reset,
    values: {
      title: title.trim(),
      summary,
      threshold: parseThreshold(),
    } satisfies TopicFormValues,
  };
}

type TopicForm = ReturnType<typeof useTopicForm>;

export function TopicFormFields({
  form,
  favorite,
  busy,
  entitySaved = false,
  autoFocus = false,
}: {
  form: TopicForm;
  favorite: ReturnType<typeof useFavoriteSelection>;
  busy: boolean;
  entitySaved?: boolean;
  autoFocus?: boolean;
}) {
  const decrement = () =>
    form.setThresholdString(
      Math.max(
        -1,
        parseFloat((form.parseThreshold() - 0.01).toFixed(2))
      ).toFixed(2)
    );
  const increment = () =>
    form.setThresholdString(
      Math.min(
        1,
        parseFloat((form.parseThreshold() + 0.01).toFixed(2))
      ).toFixed(2)
    );

  return (
    <>
      <FormRow label="Title">
        {({ id }) => (
          <TextField
            id={id}
            name="topic-title"
            value={form.title}
            onChange={(event) => form.setTitle(event.target.value)}
            required
            autoFocus={autoFocus}
            disabled={busy || entitySaved}
            fullWidth
          />
        )}
      </FormRow>
      <FormRow label="Keywords">
        {({ id }) => (
          <TextField
            id={id}
            data-testid="topic-summary"
            value={form.summary}
            onChange={(event) => form.setSummary(event.target.value)}
            multiline
            minRows={5}
            disabled={busy || entitySaved}
            fullWidth
          />
        )}
      </FormRow>
      <FormRow label="Similarity threshold">
        {({ id }) => (
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.5 }}>
            <IconButton
              title="Decrease threshold"
              size="small"
              onClick={decrement}
              disabled={busy || entitySaved}
              aria-label="Decrease threshold"
            >
              <MinusIcon small />
            </IconButton>

            <TextField
              id={id}
              value={form.thresholdString}
              onChange={(event) => form.setThresholdString(event.target.value)}
              onBlur={() =>
                form.setThresholdString(form.parseThreshold().toFixed(2))
              }
              size="small"
              disabled={busy || entitySaved}
              sx={{ width: "4rem" }}
              slotProps={{ htmlInput: { style: { textAlign: "center" } } }}
            />

            <IconButton
              title="Increase threshold"
              size="small"
              onClick={increment}
              disabled={busy || entitySaved}
              aria-label="Increase threshold"
            >
              <AddIcon small />
            </IconButton>
          </Box>
        )}
      </FormRow>
      <FavoriteDestination
        value={favorite.value}
        favorited={favorite.favorited}
        onChange={favorite.change}
        disabled={busy}
      />
    </>
  );
}
