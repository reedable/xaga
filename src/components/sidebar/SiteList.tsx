import { SiteIcon } from "../collectionIcons";
import { useCallback, useContext, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useIndexProblem } from "../../hooks/useIndexProblem";
import useRouter from "../../hooks/useRouter";
import SitesContext from "../../providers/SitesContext";
import type { Site } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import { IndexNotice, ReadErrorNotice } from "../IndexNotice";
import ExpandableList from "./ExpandableList";
import css from "./SiteList.module.css";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";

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
  const { selectSite, state } = useRouter();
  const { siteHostname } = state;
  const { countKind } = useCollectionFilter();
  const sortedSites = useMemo(
    () => sortCollections(sites, countKind),
    [sites, countKind]
  );
  // Only the index lists Sites, so the section says why it can be empty.
  const problem = useIndexProblem("rows");
  const context = useContext(SitesContext);
  const handleSelectSite = useCallback(
    (site: Site) => selectSite(site),
    [selectSite]
  );

  return (
    <ExpandableList
      section="sites"
      className={css.SiteList}
      count={sites.length}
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
          name={site.title}
          target={{ type: "site", hostname: site.id }}
          onEdit={() => onEditSite(site)}
        >
          <SidebarEntity
            component="div"
            collection={site}
            icon={SiteIcon}
            selected={siteHostname === site.id}
            onSelectCollection={handleSelectSite}
            renderSecondaryAction={() => <RowCount collection={site} />}
          />
        </CollectionContextMenu>
      ))}
    </ExpandableList>
  );
}
