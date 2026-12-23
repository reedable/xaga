import { Cancel } from "@mui/icons-material";
import { Autocomplete, Chip, InputAdornment, TextField } from "@mui/material";
import { IconButton } from "./controls/IconButton";
import type { Ref } from "react";
import type { Tag } from "../domain";
import {
  TAG_NAME_INPUT,
  sortTagsByName,
  tagNameComparison,
} from "../utils/tags";

/** A field for words, which also offers Tags while `tags` is given. */
export default function TagTextFilter({
  testId,
  className,
  inputRef,
  label,
  placeholder,
  clearLabel,
  variant,
  name,
  tags,
  unavailableTagIds = [],
  tagIds,
  onTagIdsChange,
  text,
  onTextChange,
}: {
  testId: string;
  className?: string;
  inputRef?: Ref<HTMLInputElement>;
  label: string;
  placeholder: string;
  clearLabel: string;
  variant: "standard" | "outlined";
  name: string;
  tags?: Tag[];
  /** Tags being deleted, which are not offered. */
  unavailableTagIds?: string[];
  tagIds: string[];
  onTagIdsChange: (ids: string[]) => void;
  text: string;
  onTextChange: (text: string) => void;
}) {
  if (!tags)
    return (
      <TextField
        inputRef={inputRef}
        data-testid={testId}
        className={className}
        size="small"
        fullWidth
        placeholder={placeholder}
        value={text}
        onChange={(event) => onTextChange(event.target.value)}
        variant={variant}
        slotProps={{
          htmlInput: { ...TAG_NAME_INPUT, "aria-label": label, name },
          input: {
            endAdornment: text ? (
              <InputAdornment position="end">
                <IconButton
                  title={clearLabel}
                  size="small"
                  aria-label={clearLabel}
                  onClick={() => onTextChange("")}
                  edge="end"
                >
                  <Cancel
                    sx={{ color: "text.secondary", fontSize: "1.125rem" }}
                  />
                </IconButton>
              </InputAdornment>
            ) : null,
          },
        }}
        sx={
          variant === "standard"
            ? { "& .MuiInputBase-input": { paddingLeft: "0 !important" } }
            : undefined
        }
      />
    );

  return (
    <Autocomplete
      multiple
      fullWidth
      className={className}
      options={sortTagsByName(
        tags.filter((tag) => !unavailableTagIds.includes(tag.id))
      )}
      value={tagIds.map(
        (id) =>
          tags.find((tag) => tag.id === id) ?? {
            id,
            title: "Unavailable tag",
            __kind: "tag" as const,
          }
      )}
      getOptionLabel={(tag) => tag.title}
      isOptionEqualToValue={(a, b) => a.id === b.id}
      filterSelectedOptions
      filterOptions={(options, { inputValue }) =>
        options.filter((tag) =>
          tagNameComparison(tag.title).includes(tagNameComparison(inputValue))
        )
      }
      clearOnBlur={false}
      inputValue={text}
      onInputChange={(_event, value, reason) => {
        if (reason === "input" || reason === "clear") onTextChange(value);
      }}
      onChange={(_event, values, reason) => {
        onTagIdsChange(values.map((tag) => tag.id));
        if (reason === "selectOption" || reason === "clear") onTextChange("");
      }}
      renderValue={(values, getItemProps) =>
        values.map((tag, index) => {
          const { key, ...props } = getItemProps({ index });
          return (
            <Chip
              key={key}
              {...props}
              label={tag.title}
              size="small"
              onKeyDown={(event) => {
                if (event.key === "Backspace" || event.key === "Delete")
                  event.stopPropagation();
              }}
            />
          );
        })
      }
      renderInput={(params) => (
        <TextField
          {...params}
          inputRef={inputRef}
          data-testid={testId}
          size="small"
          variant={variant}
          placeholder={placeholder}
          slotProps={{
            ...params.slotProps,
            htmlInput: {
              ...params.slotProps.htmlInput,
              ...TAG_NAME_INPUT,
              "aria-label": label,
              name,
            },
          }}
        />
      )}
    />
  );
}
