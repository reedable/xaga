import { TopicIcon } from "../collectionIcons";
import { useCallback, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import { type Topic } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import type { AddAction } from "./SidebarAddControl";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";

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
  const { selectTopic, state } = useRouter();
  const { topicId } = state;
  const { countKind } = useCollectionFilter();
  const sortedTopics = useMemo(
    () => sortCollections(topics, countKind),
    [countKind, topics]
  );

  const handleSelectTopic = useCallback(
    (topic: Topic) => selectTopic(topic),
    [selectTopic]
  );

  return (
    <ExpandableList
      section="topics"
      count={topics.length}
      label="Topics"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      addActions={addActions}
    >
      {sortedTopics.map((topic) => (
        <CollectionContextMenu
          key={topic.id}
          name={topic.title}
          target={{ type: "topic", id: topic.id }}
          onEdit={() => onEditTopic(topic)}
        >
          <SidebarEntity
            component="div"
            collection={topic}
            icon={TopicIcon}
            selected={topicId === topic.id}
            onSelectCollection={handleSelectTopic}
            renderSecondaryAction={() => <RowCount collection={topic} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
