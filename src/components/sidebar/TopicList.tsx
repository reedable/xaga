import { TopicIcon } from "../collectionIcons";
import { IconButton } from "../controls/IconButton";
import { useCallback, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import { type Topic } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import SidebarEntity from "./SidebarEntity";
import CollectionActions from "./CollectionActions";
import RowActions from "./RowActions";
import HeaderAddIcon from "./HeaderAddIcon";
import rowCss from "./RowActions.module.css";

type TopicListProps = {
  isExpanded?: boolean;
  topics: Topic[];
  total?: number;
  onEditTopic: (topic: Topic) => void;
  /** Disables the add affordance (read-only instance). */
  addDisabled?: boolean;
  onAddTopic: () => void;
  onClickHeader: () => void;
};

export default function TopicList({
  isExpanded = false,
  topics,
  total,
  onEditTopic,
  addDisabled = false,
  onAddTopic,
  onClickHeader,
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
      total={total}
      label="Topics"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      renderHeaderAction={() => (
        <span title="Add topic">
          <IconButton
            data-testid="add-topic"
            size="small"
            disabled={addDisabled}
            onClick={onAddTopic}
            aria-label="Add topic"
          >
            <HeaderAddIcon />
          </IconButton>
        </span>
      )}
    >
      {sortedTopics.map((topic) => (
        <div key={topic.id} className={rowCss.Row}>
          <SidebarEntity
            component="div"
            collection={topic}
            icon={TopicIcon}
            selected={topicId === topic.id}
            onSelectCollection={handleSelectTopic}
            renderSecondaryAction={() => (
              <RowActions collection={topic}>
                <CollectionActions
                  name={topic.title}
                  target={{ type: "topic", id: topic.id }}
                  onEdit={() => onEditTopic(topic)}
                />
              </RowActions>
            )}
          />
        </div>
      ))}
    </ExpandableList>
  );
}
