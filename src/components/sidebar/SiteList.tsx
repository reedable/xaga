import { SiteIcon } from "../collectionIcons";
import { useContext, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import SitesContext from "../../providers/SitesContext";
import type { Site } from "../../types";
import { countMatching, sortCollections } from "../../utils/collectionCounts";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";
import ExpandableList from "./ExpandableList";
import css from "./SiteList.module.css";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";
import { NameHighlightContext } from "./NameHighlightContext";

type SiteListProps = {
  isExpanded?: boolean;
  sites: Site[];
  onEditSite: (site: Site) => void;
  onClickHeader: () => void;
};

export default function SiteList({
  isExpanded = false,
  sites,
  onEditSite,
  onClickHeader,
}: SiteListProps) {
  const { selectCollection } = useRouter();
  const { listedId } = useOpenCollection();
  const { countKind } = useCollectionFilter();
  const nameText = useContext(NameHighlightContext);
  const sortedSites = useMemo(
    () => sortCollections(sites, countKind),
    [sites, countKind]
  );
  // Only the index lists Sites, so the section says why it can be empty.
  const problem = useIndexProblem("rows");
  const context = useContext(SitesContext);
  return (
    <ExpandableList
      section="sites"
      className={css.SiteList}
      count={countMatching(sites, countKind, nameText)}
      label="Sites"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
    >
      {problem && <IndexNotice problem={problem} />}
      {!problem && context?.failed && (
        <ReadErrorNotice
          subject="Sites"
          onRetry={() => void context.refreshSites()}
        />
      )}
      {sortedSites.map((site) => (
        <CollectionContextMenu
          key={site.id}
          collection={site}
          target={{ type: "site", hostname: site.id }}
          onEdit={() => onEditSite(site)}
        >
          <SidebarEntity
            component="div"
            collection={site}
            icon={SiteIcon}
            selected={listedId === site.id}
            onSelectCollection={selectCollection}
            renderSecondaryAction={() => <RowCount collection={site} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
