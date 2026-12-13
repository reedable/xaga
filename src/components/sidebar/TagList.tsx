import { LocalOffer } from "@mui/icons-material";
import { Typography } from "@mui/material";
import type { Tag } from "../../domain";
import useRouter from "../../hooks/useRouter";
import { useTags } from "../../providers/TagsContext";
import ExpandableList from "./ExpandableList";
import SidebarEntity from "./SidebarEntity";
import { TagActions } from "../TagActions";

export default function TagList({
  tags,
  isExpanded,
  onClickHeader,
}: {
  tags: Tag[];
  isExpanded: boolean;
  onClickHeader: () => void;
}) {
  const { state, selectTags } = useRouter();
  const {
    tags: definitions,
    hasLoaded,
    renaming = [],
    deleting = [],
    merging = [],
  } = useTags();
  const selected = state.tagIds ?? [];

  const options = [
    ...tags,
    ...selected
      .filter((id) => !definitions.some((tag) => tag.id === id))
      .map((id) => ({ id, name: "Unavailable tag" })),
  ].sort((a, b) =>
    a.name.localeCompare(b.name, undefined, {
      numeric: true,
      sensitivity: "base",
    })
  );

  return (
    <ExpandableList
      section="tags"
      label="Tags"
      count={tags.length}
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
    >
      {!hasLoaded && <Typography role="status">Loading tags…</Typography>}

      {options.map((tag) => (
        <div key={tag.id} className="TagActionRow">
          <SidebarEntity
            component="div"
            testId="tag-row"
            collection={{
              id: tag.id,
              title: tag.name,
              entryCount: 0,
              unreadCount: 0,
            }}
            icon={LocalOffer}
            selected={selected.includes(tag.id)}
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
            onSelectCollection={() => selectTags([tag.id])}
            renderSecondaryAction={
              definitions.some((item) => item.id === tag.id)
                ? () => <TagActions tag={tag} />
                : undefined
            }
          />
        </div>
      ))}
    </ExpandableList>
  );
}
