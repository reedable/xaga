import type { KeyboardEvent, Ref } from "react";
import {
  COLLECTION_FILTERS,
  type CollectionFilter,
} from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { useTags } from "../../providers/TagsContext";
import SegmentedControl from "../SegmentedControl";
import TagTextFilter from "../TagTextFilter";
import css from "./SidebarFilterPanel.module.css";

const labels: Record<CollectionFilter, string> = {
  unread: "Unread",
  saved: "Saved",
  all: "All",
};

export default function SidebarFilterPanel({
  id,
  inputRef,
  onDismiss,
}: {
  id: string;
  inputRef: Ref<HTMLInputElement>;
  onDismiss: () => void;
}) {
  const { filter, setFilter, libraryFilter, setLibraryFilter } =
    useCollectionFilter();
  const { tags, deleting = [] } = useTags();
  const tagsAvailable = useEmbeddingStartupState() === "available";

  function handleKeyDown(event: KeyboardEvent) {
    // Escape during text composition cancels the composition only.
    if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    onDismiss();
  }

  return (
    <div id={id} className={css.Panel} onKeyDown={handleKeyDown}>
      <SegmentedControl
        name={`${id}-choice`}
        label="Show"
        options={COLLECTION_FILTERS.map((value) => ({
          value,
          label: labels[value],
          testId: `filter-${value}`,
        }))}
        value={filter}
        onChange={setFilter}
      />

      <TagTextFilter
        inputRef={inputRef}
        testId="filter-library"
        label="Filter library"
        placeholder="Filter library"
        clearLabel="Clear library filter"
        variant="outlined"
        name="library-filter"
        tags={tagsAvailable ? tags : undefined}
        unavailableTagIds={deleting}
        tagIds={libraryFilter.tagIds}
        onTagIdsChange={(tagIds) =>
          setLibraryFilter((current) => ({ ...current, tagIds }))
        }
        text={libraryFilter.text}
        onTextChange={(text) =>
          setLibraryFilter((current) => ({ ...current, text }))
        }
      />
    </div>
  );
}
