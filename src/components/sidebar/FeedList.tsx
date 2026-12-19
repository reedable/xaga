import { Add, RssFeed } from "@mui/icons-material";
import { IconButton, Tooltip } from "@mui/material";
import { useCallback, useMemo } from "react";
import useAbortController from "../../hooks/useAbortController";
import { useFeeds } from "../../hooks/useFeeds";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import { type Feed } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import css from "./FeedList.module.css";
import SidebarEntity from "./SidebarEntity";
import CollectionActions from "./CollectionActions";
import RowActions from "./RowActions";
import rowCss from "./RowActions.module.css";

type FeedListProps = {
  isExpanded?: boolean;
  feeds: Feed[];
  total?: number;
  onEditFeed: (feed: Feed) => void;
  /** Disables the add affordance (read-only instance). */
  addDisabled?: boolean;
  onAddFeed: () => void;
  onClickHeader: () => void;
};

export default function FeedList({
  isExpanded = false,
  feeds,
  total,
  onEditFeed,
  addDisabled = false,
  onAddFeed,
  onClickHeader,
}: FeedListProps) {
  const { selectFeed, state } = useRouter();
  const { feedId } = state;
  const [, abortControllerRef] = useAbortController();
  const { loadingFeedIds } = useFeeds(abortControllerRef);
  const { countKind } = useCollectionFilter();
  const sortedFeeds = useMemo(
    () => sortCollections(feeds, countKind),
    [feeds, countKind]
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
      total={total}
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
        <div key={feed.id} className={rowCss.Row}>
          <SidebarEntity
            component="div"
            collection={feed}
            icon={RssFeed}
            loading={loadingFeedIds.has(feed.id)}
            selected={feedId === feed.id}
            onSelectCollection={handleSelectFeed}
            renderSecondaryAction={() => (
              <RowActions collection={feed}>
                <CollectionActions
                  name={feed.title}
                  target={{ type: "feed", id: feed.id }}
                  onEdit={() => onEditFeed(feed)}
                />
              </RowActions>
            )}
          />
        </div>
      ))}
    </ExpandableList>
  );
}
