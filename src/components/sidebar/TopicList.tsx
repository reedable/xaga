import { TopicIcon } from "../collectionIcons";
import { useContext, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import { type Topic } from "../../types";
import { countMatching, sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import type { AddAction } from "./SidebarAddControl";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";
import { NameHighlightContext } from "./NameHighlightContext";

type TopicListProps = {
  isExpanded?: boolean;
  topics: Topic[];
  onEditTopic: (topic: Topic) => void;
  onClickHeader: () => void;
  /** What the context menu of the section header offers. */
  addActions?: AddAction[];
};

export default function TopicList({
  isExpanded = false,
  topics,
  onEditTopic,
  onClickHeader,
  addActions,
}: TopicListProps) {
  const { selectCollection } = useRouter();
  const { listedId } = useOpenCollection();
  const { countKind } = useCollectionFilter();
  const nameText = useContext(NameHighlightContext);
  const sortedTopics = useMemo(
    () => sortCollections(topics, countKind),
    [countKind, topics]
  );

  return (
    <ExpandableList
      section="topics"
      count={countMatching(topics, countKind, nameText)}
      label="Topics"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      addActions={addActions}
    >
      {sortedTopics.map((topic) => (
        <CollectionContextMenu
          key={topic.id}
          collection={topic}
          target={{ type: "topic", id: topic.id }}
          onEdit={() => onEditTopic(topic)}
        >
          <SidebarEntity
            component="div"
            collection={topic}
            icon={TopicIcon}
            selected={listedId === topic.id}
            onSelectCollection={selectCollection}
            renderSecondaryAction={() => <RowCount collection={topic} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
