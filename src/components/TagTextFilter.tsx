import { ClearIcon } from "./icons/ClearIcon";
import {
  Autocomplete,
  InputAdornment,
  ListSubheader,
  Menu,
  MenuItem,
  TextField,
  type AutocompleteRenderInputParams,
} from "@mui/material";
import { useId, useRef, useState, type Ref } from "react";
import type { Tag } from "../domain";
import {
  groupTagsByFirstCharacter,
  tagGroupLabel,
  textBeforeTag,
} from "../utils/tags";
import { LITERAL_INPUT } from "../utils/literalInput";
import { DownChevron } from "./icons/Chevrons";
import { Button } from "./controls/Button";
import { IconButton } from "./controls/IconButton";
import { TagChip } from "./TagChip";
import css from "./TagTextFilter.module.css";

/** A field for words. While `tags` is given, the Tags that match the last words
 *  are offered below it, a button beside it lists every Tag to add, and the chosen
 *  Tags are under both, on as many lines as they need. */
export default function TagTextFilter({
  testId,
  inputRef,
  label,
  placeholder,
  clearLabel,
  name,
  tags,
  unavailableTagIds = [],
  tagIds,
  onTagIdsChange,
  text,
  onTextChange,
}: {
  testId: string;
  inputRef?: Ref<HTMLInputElement>;
  label: string;
  placeholder: string;
  clearLabel: string;
  name: string;
  tags?: Tag[];
  /** Tags being deleted, which are not offered. */
  unavailableTagIds?: string[];
  tagIds: string[];
  onTagIdsChange: (ids: string[]) => void;
  text: string;
  onTextChange: (text: string) => void;
}) {
  const root = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLDivElement>(null);
  const menuId = useId();
  // The element the menu opens below, and takes its least width from.
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const menuOpen = !!menuAnchor;
  const focusField = () => root.current?.querySelector("input")?.focus();

  const groups = groupTagsByFirstCharacter(
    (tags ?? []).filter(
      (tag) => !tagIds.includes(tag.id) && !unavailableTagIds.includes(tag.id)
    )
  );
  const matches = groups.flatMap((group) =>
    group.tags
      .filter((tag) => textBeforeTag(text, tag) !== undefined)
      .map((tag) => ({ ...tag, group: tagGroupLabel(group) }))
  );

  const renderField = (params?: AutocompleteRenderInputParams) => (
    <TextField
      {...params}
      inputRef={inputRef}
      data-testid={testId}
      size="small"
      fullWidth
      placeholder={placeholder}
      {...(!params && {
        value: text,
        onChange: (event) => onTextChange(event.target.value),
      })}
      onKeyDown={(event) => {
        if (event.key === "Backspace" && !text && tags && tagIds.length)
          onTagIdsChange(tagIds.slice(0, -1));
      }}
      slotProps={{
        ...params?.slotProps,
        htmlInput: {
          ...params?.slotProps.htmlInput,
          ...LITERAL_INPUT,
          "aria-label": label,
          name,
        },
        input: {
          ...params?.slotProps.input,
          endAdornment: text ? (
            <InputAdornment position="end">
              <IconButton
                title={clearLabel}
                size="small"
                aria-label={clearLabel}
                onClick={() => {
                  onTextChange("");
                  focusField();
                }}
                edge="end"
              >
                <ClearIcon className={css.ClearIcon} />
              </IconButton>
            </InputAdornment>
          ) : null,
        },
      }}
    />
  );

  return (
    <div ref={root} className={css.TagTextFilter}>
      <div ref={field} className={css.Field}>
        {!tags ? (
          renderField()
        ) : (
          <>
            <Autocomplete
              // With freeSolo, nothing opens when no Tag matches: the words
              // filter by themselves.
              freeSolo
              disableClearable
              fullWidth
              options={matches}
              filterOptions={(options) => options}
              groupBy={(option) =>
                typeof option === "string" ? "" : option.group
              }
              getOptionLabel={(option) =>
                typeof option === "string" ? option : option.title
              }
              getOptionKey={(option) =>
                typeof option === "string" ? option : option.id
              }
              value=""
              inputValue={text}
              onInputChange={(_event, value, reason) => {
                if (reason === "input") onTextChange(value);
              }}
              onChange={(_event, option) => {
                // Return with no Tag highlighted gives the words themselves.
                if (typeof option === "string") return;
                onTagIdsChange([...tagIds, option.id]);
                // The words before the Tag's own still filter as text.
                onTextChange(textBeforeTag(text, option) ?? "");
              }}
              slotProps={{
                popper: { className: css.Matches, placement: "bottom-start" },
              }}
              renderInput={renderField}
            />
            <IconButton
              data-testid="filter-tags"
              variant="normal"
              title="Filter by tags"
              aria-label="Filter by tags"
              aria-haspopup="menu"
              aria-expanded={menuOpen}
              aria-controls={menuOpen ? menuId : undefined}
              disabled={!groups.length}
              onClick={() => setMenuAnchor(field.current)}
            >
              <DownChevron className={css.MenuIcon} />
            </IconButton>
            <Menu
              id={menuId}
              className={css.TagMenu}
              anchorEl={menuAnchor}
              marginThreshold={8}
              open={menuOpen}
              onClose={() => setMenuAnchor(null)}
              transitionDuration={0}
              slotProps={{
                list: { "aria-label": "Tags" },
                paper: { style: { minWidth: menuAnchor?.offsetWidth } },
              }}
            >
              {groups.flatMap((group) => [
                <ListSubheader key={group.key} role="presentation">
                  {tagGroupLabel(group)}
                </ListSubheader>,
                ...group.tags.map((tag) => (
                  <MenuItem
                    key={tag.id}
                    onClick={() => {
                      onTagIdsChange([...tagIds, tag.id]);
                      setMenuAnchor(null);
                    }}
                  >
                    {tag.title}
                  </MenuItem>
                )),
              ])}
            </Menu>
          </>
        )}
      </div>

      {tags && tagIds.length > 0 && (
        <div className={css.Tags} role="group" aria-label="Tags">
          {tagIds.map((id) => (
            <TagChip
              key={id}
              title={
                tags.find((tag) => tag.id === id)?.title ?? "Unavailable Tag"
              }
              selected
              onClick={() => {
                onTagIdsChange(tagIds.filter((item) => item !== id));
                focusField();
              }}
            />
          ))}
          <Button
            data-testid="clear-filter-tags"
            size="small"
            capsule
            className={css.ClearTags}
            onClick={() => {
              onTagIdsChange([]);
              focusField();
            }}
          >
            Clear Tags
          </Button>
        </div>
      )}
    </div>
  );
}
