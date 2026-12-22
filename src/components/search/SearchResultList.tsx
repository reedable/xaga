import { Circle } from "@mui/icons-material";
import {
  Collapse,
  LinearProgress,
  List,
  ListItemButton,
  ListItemText,
  Typography,
} from "@mui/material";
import { ToggleButton, ToggleButtonGroup } from "../controls/ToggleButton";
import { useEffect, useMemo, useState } from "react";
import useAbortController from "../../hooks/useAbortController";
import { useEvents } from "../../hooks/useEvents";
import { useFeeds } from "../../hooks/useFeeds";
import useRouter from "../../hooks/useRouter";
import useSearch from "../../hooks/useSearch";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import {
  isPartialAnnotation,
  isEntry,
  isFeed,
  isTopic,
  type Ranked,
  type ManagedEntity,
} from "../../types";
import cx from "../../utils/cx";
import formatByline from "../../utils/formatByline";
import Quotes from "../Quotes";
import { SearchInput } from "../SearchInput";
import css from "./SearchResultList.module.css";

type TypeFilter = "entries" | "topics" | "annotations" | "feeds";

interface SearchResultListProps {
  className?: string;
  searchQuery: string;
  onSaveAsTopic?: (title: string) => void;
}

export function SearchResultList({
  className,
  searchQuery,
  onSaveAsTopic,
}: SearchResultListProps) {
  const { selectEntity, state, clearSearch } = useRouter();
  const { entryId } = state;
  const { loading, error, search } = useSearch();
  const embeddingStartupState = useEmbeddingStartupState();
  const { onUnreadChanged, onBookmarkChanged } = useEvents();
  const [, abortControllerRef] = useAbortController();
  const { feeds } = useFeeds(abortControllerRef);
  const [results, setResults] = useState<Ranked<ManagedEntity>[]>([]);
  const [typeFilter, setTypeFilter] = useState<TypeFilter>("entries");

  const visibleResults = useMemo((): ManagedEntity[] => {
    if (typeFilter === "topics") return results.filter(isTopic);
    if (typeFilter === "annotations")
      return results.filter(isPartialAnnotation);
    if (typeFilter === "feeds") {
      // Hybrid: name-matches first (local title/URL filter over all feeds), then the
      // semantic feed hits from the unified search appended after, deduped by id.
      const query = searchQuery.trim().toLowerCase();
      const nameMatched = query
        ? feeds.filter(
            (feed) =>
              feed.title.toLowerCase().includes(query) ||
              feed.url.toLowerCase().includes(query)
          )
        : [];
      const seen = new Set(nameMatched.map((feed) => feed.id));
      const semantic = results
        .filter(isFeed)
        .filter((feed) => !seen.has(feed.id));
      return [...nameMatched, ...semantic];
    }
    return results.filter(isEntry);
  }, [results, typeFilter, feeds, searchQuery]);

  useEffect(() => {
    (async () => {
      setResults([]);

      if (embeddingStartupState === "available" && searchQuery.trim().length) {
        const r = await search(searchQuery);
        if (r) setResults(r);
      }
    })();
  }, [searchQuery, search, embeddingStartupState]);

  useEffect(() => {
    return onUnreadChanged((entries) => {
      const changes = new Map(entries.map((entry) => [entry.id, entry]));
      setResults((prev) =>
        prev.map((entity) => {
          const entry = changes.get(entity.id);
          return entry ? { ...entity, ...entry } : entity;
        })
      );
    });
  }, [onUnreadChanged]);

  useEffect(() => {
    return onBookmarkChanged((entry) => {
      setResults((prev) =>
        prev.map((p) => (p.id === entry.id ? { ...p, ...entry } : p))
      );
    });
  }, [onBookmarkChanged]);

  return (
    <div className={cx(className, css.EntityList)}>
      <SearchInput
        className={css.SearchInput}
        onClear={clearSearch}
        onSaveAsTopic={onSaveAsTopic}
        disabled={embeddingStartupState !== "available"}
      />

      {embeddingStartupState !== "available" && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography variant="body2" color="text.secondary">
            Search is unavailable because embedding startup did not complete.
          </Typography>
        </div>
      )}

      {embeddingStartupState === "available" && searchQuery && (
        <div className={css.Header}>
          <Typography variant="overline" color="text.secondary">
            Results for: {searchQuery}
          </Typography>
          <ToggleButtonGroup
            aria-label="Filter by type"
            className={css.FilterButtonGroup}
            exclusive
            value={typeFilter}
            onChange={(_, v) => {
              if (v) setTypeFilter(v);
            }}
          >
            <ToggleButton size="medium" value="entries" aria-label="Entries">
              Entries
            </ToggleButton>
            <ToggleButton size="medium" value="topics" aria-label="Topics">
              Topics
            </ToggleButton>
            <ToggleButton
              size="medium"
              value="annotations"
              aria-label="Annotations"
            >
              Annotations
            </ToggleButton>
            <ToggleButton size="medium" value="feeds" aria-label="Feeds">
              Feeds
            </ToggleButton>
          </ToggleButtonGroup>
        </div>
      )}

      {embeddingStartupState === "available" && (
        <div>
          <Collapse in={loading}>
            <LinearProgress variant="indeterminate" />
          </Collapse>
        </div>
      )}

      {embeddingStartupState === "available" && !!error && !loading && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography variant="body2" color="error">
            Search failed
          </Typography>
        </div>
      )}

      {embeddingStartupState === "available" && !searchQuery && !loading && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography variant="body2" color="text.disabled">
            Type to search
          </Typography>
        </div>
      )}

      {embeddingStartupState === "available" &&
        searchQuery &&
        !error &&
        !loading &&
        visibleResults.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            <Typography variant="body2" color="text.disabled">
              {`No ${typeFilter} for "${searchQuery}"`}
            </Typography>
          </div>
        )}

      {embeddingStartupState === "available" && visibleResults.length > 0 && (
        <List className={css.List} disablePadding>
          {visibleResults.map((entity) => (
            <div key={entity.id} className={css.ListEntity}>
              <ListItemButton
                className={css.ListItemButton}
                selected={entryId === entity.id}
                onClick={() => selectEntity(entity)}
              >
                <ListItemText
                  primary={
                    <Quotes
                      quoted={isPartialAnnotation(entity)}
                      color={
                        isPartialAnnotation(entity) ? entity.color : undefined
                      }
                    >
                      {entity.title}
                    </Quotes>
                  }
                  secondary={
                    <>
                      {isEntry(entity) && entity.isUnread && (
                        <Circle className={css.UnreadIcon} color="primary" />
                      )}
                      <span>{formatByline(entity)}</span>
                    </>
                  }
                  slotProps={{
                    primary: { className: css.Primary },
                    secondary: { className: css.Secondary },
                  }}
                />
              </ListItemButton>
            </div>
          ))}
        </List>
      )}

      {embeddingStartupState === "available" &&
        searchQuery &&
        loading &&
        results.length === 0 && (
          <div className={cx(css.List, css.Placeholder)}>
            <Typography variant="body2" color="text.disabled">
              Searching…
            </Typography>
          </div>
        )}
    </div>
  );
}
