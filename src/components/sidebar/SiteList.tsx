import { SiteIcon } from "../collectionIcons";
import { useCallback, useMemo } from "react";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import useRouter from "../../hooks/useRouter";
import type { Site } from "../../types";
import { sortCollections } from "../../utils/collectionCounts";
import ExpandableList from "./ExpandableList";
import css from "./SiteList.module.css";
import SidebarEntity from "./SidebarEntity";
import CollectionContextMenu from "./CollectionContextMenu";
import RowCount from "./RowCount";

type SiteListProps = {
  isExpanded?: boolean;
  sites: Site[];
  total?: number;
  onEditSite: (site: Site) => void;
  onClickHeader: () => void;
};

export default function SiteList({
  isExpanded = false,
  sites,
  total,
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
  const handleSelectSite = useCallback(
    (site: Site) => selectSite(site),
    [selectSite]
  );

  return (
    <ExpandableList
      section="sites"
      className={css.SiteList}
      count={sites.length}
      total={total}
      label="Sites"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
    >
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
