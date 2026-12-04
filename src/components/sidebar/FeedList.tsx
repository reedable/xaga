import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { Add, RssFeed } from "@mui/icons-material";
import { IconButton, Tooltip } from "@mui/material";
import { useCallback, useMemo } from "react";
import useAbortController from "../../hooks/useAbortController";
import { useFeeds } from "../../hooks/useFeeds";
import { useSidebarSort } from "../../hooks/useSidebarSort";
import useRouter from "../../hooks/useRouter";
import { type Feed } from "../../types";
import sortSidebarCollections from "../../utils/sortSidebarCollections";
import ExpandableList from "./ExpandableList";
import css from "./FeedList.module.css";
import SidebarEntity from "./SidebarEntity";
import UnreadCount from "./UnreadCount";

type FeedListProps = {
  isExpanded?: boolean;
  feeds: Feed[];
  /** Disables the add affordance (read-only instance). */
  addDisabled?: boolean;
  onAddFeed: () => void;
  onClickHeader: () => void;
};

export default function FeedList({
  isExpanded = false,
  feeds,
  addDisabled = false,
  onAddFeed,
  onClickHeader,
}: FeedListProps) {
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { selectFeed, state } = useRouter();
  const { feedId } = state;
  const [, abortControllerRef] = useAbortController();
  const { loadingFeedIds } = useFeeds(abortControllerRef);
  const [sortMode] = useSidebarSort();
  const sortedFeeds = useMemo(
    () => sortSidebarCollections(feeds, sortMode),
    [feeds, sortMode]
  );

  const handleSelectFeed = useCallback(
    (feed: Feed) => selectFeed(feed),
    [selectFeed]
  );

  return (
    <ExpandableList
      section="feeds"
      className={css.FeedList}
      count={feeds.length}
      label="Feeds"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      renderHeaderAction={() => (
        <Tooltip title="Add feed">
          {/* span keeps the Tooltip working when the button is disabled */}
          <span>
            <IconButton
              data-testid="add-feed"
              size="small"
              disabled={addDisabled}
              onClick={onAddFeed}
              aria-label="Add feed"
            >
              <Add className={css.AddIcon} />
            </IconButton>
          </span>
        </Tooltip>
      )}
    >
      {sortedFeeds.map((feed) => (
        <SidebarEntity
          component="div"
          collection={feed}
          key={feed.id}
          icon={RssFeed}
          loading={loadingFeedIds.has(feed.id)}
          selected={feedId === feed.id}
          onSelectCollection={handleSelectFeed}
          renderSecondaryAction={
            indexing
              ? () => <UnreadCount count={feed.unreadCount} />
              : undefined
          }
        />
      ))}
    </ExpandableList>
  );
}
