import { TagIcon } from "../collectionIcons";
import { useContext } from "react";
import { Typography } from "@mui/material";
import type { Tag } from "../../domain";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import { useTags } from "../../providers/TagsContext";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useTagCounts } from "../../providers/TagCountsContext";
import { useLibraryMatches } from "../../providers/LibraryMatchesContext";
import {
  countMatching,
  findCounts,
  sortCollections,
  type HeldPlace,
} from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import SidebarEntity from "./SidebarEntity";
import { TagContextMenu } from "../TagActions";
import RowCount from "./RowCount";
import { NameHighlightContext } from "./NameHighlightContext";

export default function TagList({
  tags,
  isExpanded,
  onClickHeader,
}: {
  tags: (Tag & { held?: HeldPlace })[];
  isExpanded: boolean;
  onClickHeader: () => void;
}) {
  const { state, selectCollection } = useRouter();
  const {
    tags: definitions,
    hasLoaded,
    renaming = [],
    deleting = [],
    merging = [],
  } = useTags();
  const { listedId } = useOpenCollection();
  const selected = state.tagIds ?? [];
  const { countKind } = useCollectionFilter();
  const nameText = useContext(NameHighlightContext);
  const tagCounts = useTagCounts();
  const matchCounts = useLibraryMatches()?.tags;

  const options = sortCollections(
    [
      ...tags,
      ...selected
        .filter((id) => !definitions.some((tag) => tag.id === id))
        .map((id) => ({
          id,
          title: "Unavailable Tag",
          __kind: "tag" as const,
          held: undefined,
        })),
    ].map((tag) => ({
      tag,
      held: tag.held,
      title: tag.title,
      entryCount: 0,
      ...findCounts(tagCounts, tag.id),
      matchCount: matchCounts && (matchCounts.get(tag.id) ?? 0),
    })),
    countKind
  );

  return (
    <ExpandableList
      section="tags"
      label="Tags"
      count={countMatching(options, countKind, nameText)}
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
    >
      {!hasLoaded && <Typography role="status">Loading tags…</Typography>}

      {options.map(({ tag, ...counted }) => {
        const row = (
          <SidebarEntity
            component="div"
            testId="tag-row"
            collection={counted}
            icon={TagIcon}
            selected={listedId === tag.id || selected.includes(tag.id)}
            status={
              deleting.includes(tag.id)
                ? "Deleting…"
                : merging.some((merge) => merge.survivorId === tag.id)
                  ? "Merging…"
                  : renaming.includes(tag.id)
                    ? "Renaming…"
                    : undefined
            }
            // Choosing a tag replaces the selection; choosing it again keeps it.
            onSelectCollection={() => selectCollection(tag)}
            renderSecondaryAction={() => <RowCount collection={counted} />}
          />
        );
        return definitions.some((item) => item.id === tag.id) ? (
          <TagContextMenu key={tag.id} tag={tag} counted={counted}>
            {row}
          </TagContextMenu>
        ) : (
          <div key={tag.id}>{row}</div>
        );
      })}
    </ExpandableList>
  );
}
