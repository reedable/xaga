import { Typography } from "@mui/material";
import { useId } from "react";
import {
  COLLECTION_FILTERS,
  type CollectionFilter,
} from "../../collectionFilter";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import {
  useIndexProblem,
  type IndexProblem,
} from "../../hooks/useIndexProblem";
import { useIndexStatus } from "../../providers/IndexStatusContext";
import { useTags } from "../../providers/TagsContext";
import SegmentedControl from "../SegmentedControl";
import TagTextFilter from "../TagTextFilter";
import css from "./SidebarFilterPanel.module.css";

const labels: Record<CollectionFilter, string> = {
  unread: "Unread",
  saved: "Saved",
  all: "All",
};

/** What the problem means for the Sidebar. The open list explains the problem itself. */
const indexNotes: Record<IndexProblem, string> = {
  preparing: "Counts appear when the library index is ready.",
  not_built: "Counts and filtering by Tag need the library index.",
  failed: "Counts and filtering by Tag are unavailable.",
  incomplete: "Counts and filter results are incomplete.",
};

/** The filter above All Items: which items to show, and by which tags or words. */
export default function SidebarFilterPanel() {
  const id = useId();
  const { filter, setFilter, libraryFilter, setLibraryFilter } =
    useCollectionFilter();
  const { tags, deleting = [] } = useTags();
  const problem = useIndexProblem("rows");
  const tagsAvailable = useIndexStatus()?.state === "ready";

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

      {problem && (
        <Typography
          role="status"
          data-testid="sidebar-index-note"
          data-problem={problem}
          variant="body2"
          color="text.secondary"
        >
          {indexNotes[problem]}
        </Typography>
      )}
    </div>
  );
}
