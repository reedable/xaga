import { FeedIcon } from "../collectionIcons";
import { useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import { type Feed } from "../../types";
import { displayTitle } from "../../text/displayText";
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
  const { selectCollection } = useRouter();
  const { listedId } = useOpenCollection();
  const { countKind } = useCollectionFilter();
  const sortedFeeds = useMemo(
    () => sortCollections(feeds, countKind),
    [feeds, countKind]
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
          name={displayTitle(feed)}
          target={{ type: "feed", id: feed.id }}
          onEdit={() => onEditFeed(feed)}
        >
          <SidebarEntity
            component="div"
            collection={feed}
            icon={FeedIcon}
            selected={listedId === feed.id}
            onSelectCollection={selectCollection}
            renderSecondaryAction={() => <RowCount collection={feed} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
