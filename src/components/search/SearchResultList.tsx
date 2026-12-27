import { CircleIcon } from "../icons/CircleIcon";
import {
  Collapse,
  LinearProgress,
  List,
  ListItemButton,
  ListItemText,
  Typography,
} from "@mui/material";
import { useEffect, useId, useMemo, useState } from "react";
import useAbortController from "../../hooks/useAbortController";
import { useEvents } from "../../hooks/useEvents";
import { useFeeds } from "../../hooks/useFeeds";
import useRouter from "../../hooks/useRouter";
import { useWindowDrag } from "../../hooks/useWindowDrag";
import useSearch from "../../hooks/useSearch";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";
import type { EmbeddingStartupState } from "../../platform/Platform";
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
import { displayTitle } from "../../text/displayText";
import Quotes from "../Quotes";
import SegmentedControl from "../SegmentedControl";
import { SearchInput } from "../SearchInput";
import css from "./SearchResultList.module.css";

type TypeFilter = "entries" | "topics" | "feeds";

const TYPE_FILTERS = [
  { value: "entries", label: "Entries", testId: "search-type-entries" },
  { value: "topics", label: "Topics", testId: "search-type-topics" },
  { value: "feeds", label: "Feeds", testId: "search-type-feeds" },
] as const;

/** Why Text Search cannot run although the index can be read. */
function describeModel(state: EmbeddingStartupState): string {
  switch (state) {
    case "disabled":
      return "Turn on Index documents in Settings → General to use Text Search.";
    case "missing":
    case "download_failed":
    case "download_busy":
      return "Text Search needs the search model, which is not installed.";
    case "loading":
    case "awaiting_library_choice":
    case "downloading":
    case "validating":
    case "installing":
    case "initializing":
      return "Preparing Text Search…";
    default:
      return "Text Search is unavailable because Xaga couldn’t start the search model. Restart Xaga to retry.";
  }
}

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
  const drag = useWindowDrag();
  // The inline panel and the drawer are both mounted, so each needs its own group.
  const filterName = useId();
  const { loading, error, search } = useSearch();
  const embeddingStartupState = useEmbeddingStartupState();
  const problem = useIndexProblem("vectors");
  const indexBlocked = !!problem && problem !== "incomplete";
  const modelReady = embeddingStartupState === "available";
  const available = modelReady && !indexBlocked;
  // Retry reads the same query again and keeps its results until it succeeds.
  const [attempt, setAttempt] = useState(0);
  const [resultQuery, setResultQuery] = useState<string>();
  const { onUnreadChanged, onBookmarkChanged } = useEvents();
  const [, abortControllerRef] = useAbortController();
  const { feeds } = useFeeds(abortControllerRef);
  const [allResults, setResults] = useState<Ranked<ManagedEntity>[]>([]);
  const [typeFilter, setTypeFilter] = useState<TypeFilter>("entries");

  const results = useMemo(
    () => (resultQuery === searchQuery ? allResults : []),
    [allResults, resultQuery, searchQuery]
  );

  const visibleResults = useMemo((): ManagedEntity[] => {
    if (typeFilter === "topics") return results.filter(isTopic);
    if (typeFilter === "feeds") {
      // Hybrid: name-matches first (local title/URL filter over all feeds), then the
      // semantic feed hits from the unified search appended after, deduped by id.
      const query = searchQuery.trim().toLowerCase();
      const nameMatched = query
        ? feeds.filter(
            (feed) =>
              displayTitle(feed).toLowerCase().includes(query) ||
              feed.url.toLowerCase().includes(query)
          )
        : [];
      const seen = new Set(nameMatched.map((feed) => feed.id));
      const semantic = results
        .filter(isFeed)
        .filter((feed) => !seen.has(feed.id));
      return [...nameMatched, ...semantic];
    }
    return results.filter(
      (entity) => isEntry(entity) || isPartialAnnotation(entity)
    );
  }, [results, typeFilter, feeds, searchQuery]);

  useEffect(() => {
    (async () => {
      if (!available || !searchQuery.trim().length) return;
      const r = await search(searchQuery);
      if (r) {
        setResults(r);
        setResultQuery(searchQuery);
      }
    })();
    // An index that has since been completed can hold more results.
  }, [searchQuery, search, available, problem, attempt]);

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
      <div className={css.InputRow} {...drag}>
        <SearchInput
          className={css.SearchInput}
          onClear={clearSearch}
          onSaveAsTopic={onSaveAsTopic}
          disabled={!available}
        />
      </div>

      {problem && <IndexNotice problem={problem} />}

      {!modelReady && !indexBlocked && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography
            role="status"
            data-testid="search-model-status"
            variant="body2"
            color="text.secondary"
          >
            {describeModel(embeddingStartupState)}
          </Typography>
        </div>
      )}

      {available && searchQuery && (
        <div className={css.Header}>
          <span className={css.Heading}>Results for “{searchQuery}”</span>
          <SegmentedControl<TypeFilter>
            name={filterName}
            label="Filter by type"
            size="compact"
            options={TYPE_FILTERS}
            value={typeFilter}
            onChange={setTypeFilter}
          />
        </div>
      )}

      {available && (
        <div>
          <Collapse in={loading}>
            <LinearProgress variant="indeterminate" />
          </Collapse>
        </div>
      )}

      {available && !!error && !loading && (
        <ReadErrorNotice
          subject="the search results"
          onRetry={() => setAttempt((value) => value + 1)}
        />
      )}

      {available && !searchQuery && !loading && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography variant="body2" color="text.disabled">
            Type to search
          </Typography>
        </div>
      )}

      {available &&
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

      {available && visibleResults.length > 0 && (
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
                      {displayTitle(entity)}
                    </Quotes>
                  }
                  secondary={
                    <>
                      {isEntry(entity) && entity.isUnread && (
                        <CircleIcon
                          filled
                          className={css.UnreadIcon}
                          data-testid="unread-icon"
                        />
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

      {available && searchQuery && loading && results.length === 0 && (
        <div className={cx(css.List, css.Placeholder)}>
          <Typography variant="body2" color="text.disabled">
            Searching…
          </Typography>
        </div>
      )}
    </div>
  );
}
