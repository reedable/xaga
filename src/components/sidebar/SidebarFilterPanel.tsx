import { useId } from "react";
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

/** The filter above All items: which items to show, and by which tags or words. */
export default function SidebarFilterPanel() {
  const id = useId();
  const { filter, setFilter, libraryFilter, setLibraryFilter } =
    useCollectionFilter();
  const { tags, deleting = [] } = useTags();
  const tagsAvailable = useEmbeddingStartupState() === "available";

  return (
    <div className={css.Panel}>
      <SegmentedControl
        variant="primary"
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
        testId="filter-library"
        label="Filter library"
        placeholder="Filter library"
        clearLabel="Clear library filter"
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
