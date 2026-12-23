import { FeedIcon } from "../collectionIcons";
import { useCallback, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import { type Feed } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import type { AddAction } from "./SidebarAddControl";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";

type FeedListProps = {
  isExpanded?: boolean;
  feeds: Feed[];
  onEditFeed: (feed: Feed) => void;
  onClickHeader: () => void;
  /** What the context menu of the section header offers. */
  addActions?: AddAction[];
};

export default function FeedList({
  isExpanded = false,
  feeds,
  onEditFeed,
  onClickHeader,
  addActions,
}: FeedListProps) {
  const { selectFeed, state } = useRouter();
  const { feedId } = state;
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
      count={feeds.length}
      label="Feeds"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      addActions={addActions}
    >
      {sortedFeeds.map((feed) => (
        <CollectionContextMenu
          key={feed.id}
          name={feed.title}
          target={{ type: "feed", id: feed.id }}
          onEdit={() => onEditFeed(feed)}
        >
          <SidebarEntity
            component="div"
            collection={feed}
            icon={FeedIcon}
            selected={feedId === feed.id}
            onSelectCollection={handleSelectFeed}
            renderSecondaryAction={() => <RowCount collection={feed} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
