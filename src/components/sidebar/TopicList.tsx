import { Add, Feed as FeedIcon } from "@mui/icons-material";
import { IconButton, Tooltip } from "@mui/material";
import { useCallback, useMemo } from "react";
import useAbortController from "../../hooks/useAbortController";
import { useFeeds } from "../../hooks/useFeeds";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import { type Topic } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import SidebarEntity from "./SidebarEntity";
import css from "./TopicList.module.css";
import CollectionCount from "./CollectionCount";

type TopicListProps = {
  isExpanded?: boolean;
  topics: Topic[];
  total?: number;
  /** Disables the add affordance (read-only instance). */
  addDisabled?: boolean;
  onAddTopic: () => void;
  onClickHeader: () => void;
};

export default function TopicList({
  isExpanded = false,
  topics,
  total,
  addDisabled = false,
  onAddTopic,
  onClickHeader,
}: TopicListProps) {
  const { selectTopic, state } = useRouter();
  const { topicId } = state;
  const [, abortControllerRef] = useAbortController();
  const { loadingFeedIds } = useFeeds(abortControllerRef);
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
      className={css.TopicList}
      count={topics.length}
      total={total}
      label="Topics"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      renderHeaderAction={() => (
        <Tooltip title="Add topic">
          {/* span keeps the Tooltip working when the button is disabled */}
          <span>
            <IconButton
              data-testid="add-topic"
              size="small"
              disabled={addDisabled}
              onClick={onAddTopic}
              aria-label="Add topic"
            >
              <Add className={css.AddIcon} />
            </IconButton>
          </span>
        </Tooltip>
      )}
    >
      {sortedTopics.map((topic) => (
        <SidebarEntity
          component="div"
          collection={topic}
          key={topic.id}
          icon={FeedIcon}
          loading={loadingFeedIds.size > 0}
          selected={topicId === topic.id}
          onSelectCollection={handleSelectTopic}
          renderSecondaryAction={() => <CollectionCount collection={topic} />}
        />
      ))}
    </ExpandableList>
  );
}
