import { Clear, FilterList } from "@mui/icons-material";
import {
  Badge,
  FormControl,
  FormControlLabel,
  FormLabel,
  IconButton,
  InputAdornment,
  Popover,
  Radio,
  RadioGroup,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import { useId, useRef, useState } from "react";
import {
  COLLECTION_FILTERS,
  isCollectionFilter,
  type CollectionFilter,
} from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";

const labels: Record<CollectionFilter, string> = {
  unread: "Unread",
  saved: "Saved",
  all: "All",
};

export default function SidebarFilterControl({
  className,
  menuAnchor,
  nameFilter,
  onNameFilterChange,
}: {
  className?: string;
  menuAnchor: () => HTMLElement | null;
  nameFilter: string;
  onNameFilterChange: (text: string) => void;
}) {
  const { filter, setFilter } = useCollectionFilter();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const popupId = useId();
  const titleId = useId();
  const optionsId = useId();
  const active = filter !== "all" || !!nameFilter.trim();

  const label = active
    ? "Filter collections and items (filter active)"
    : "Filter collections and items";

  return (
    <>
      <Tooltip title={label} disableInteractive>
        <IconButton
          data-testid="sidebar-filter-trigger"
          className={className}
          size="small"
          aria-label={label}
          aria-haspopup="dialog"
          aria-controls={anchor ? popupId : undefined}
          aria-expanded={!!anchor}
          onClick={(event) => setAnchor(event.currentTarget)}
        >
          <Badge color="primary" variant="dot" invisible={!active}>
            <FilterList fontSize="small" />
          </Badge>
        </IconButton>
      </Tooltip>

      <Popover
        transitionDuration={0}
        anchorEl={() => menuAnchor() ?? anchor!}
        anchorOrigin={{ vertical: "bottom", horizontal: "right" }}
        transformOrigin={{ vertical: "top", horizontal: "left" }}
        slotProps={{
          paper: {
            id: popupId,
            role: "dialog",
            "aria-modal": true,
            "aria-labelledby": titleId,
            sx: {
              marginLeft: "0.5rem",
              padding: "1rem",
              width: "20rem",
              maxWidth: "calc(100% - 2rem)",
              maxHeight: "calc(100% - 2rem)",
              display: "flex",
              flexDirection: "column",
              gap: "1rem",
            },
          },
        }}
        open={!!anchor}
        onClose={() => setAnchor(null)}
      >
        <Typography id={titleId} component="h2" variant="subtitle1">
          Filter collections and items
        </Typography>

        <FormControl>
          <FormLabel id={optionsId}>Show</FormLabel>
          <RadioGroup
            aria-labelledby={optionsId}
            name="collection-filter"
            value={filter}
            onChange={(_event, value) => {
              if (isCollectionFilter(value)) setFilter(value);
            }}
          >
            {COLLECTION_FILTERS.map((value) => (
              <FormControlLabel
                key={value}
                value={value}
                label={labels[value]}
                control={
                  <Radio
                    size="small"
                    autoFocus={filter === value}
                    slotProps={{
                      input: { ...{ "data-testid": `filter-${value}` } },
                    }}
                  />
                }
              />
            ))}
          </RadioGroup>
        </FormControl>

        <TextField
          inputRef={filterRef}
          label="Filter collections"
          size="small"
          value={nameFilter}
          onChange={(event) => onNameFilterChange(event.target.value)}
          slotProps={{
            htmlInput: { "data-testid": "filter-collections" },
            input: {
              endAdornment: nameFilter ? (
                <InputAdornment position="end">
                  <Tooltip title="Clear collection filter">
                    <IconButton
                      data-testid="clear-collection-filter"
                      aria-label="Clear collection filter"
                      edge="end"
                      size="small"
                      onClick={() => {
                        onNameFilterChange("");
                        filterRef.current?.focus();
                      }}
                    >
                      <Clear fontSize="small" />
                    </IconButton>
                  </Tooltip>
                </InputAdornment>
              ) : null,
            },
          }}
        />
      </Popover>
    </>
  );
}
