import FavoriteTree from "./FavoriteTree";
import {
  countFavorites,
  filterFavoriteTree,
  projectFavoriteTree,
  favoriteReference,
  type ResolvedFavoriteNode,
  type ResolvedFavorite,
} from "../../utils/projectFavoriteTree";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { matchesPresentCount } from "../../utils/collectionCounts";
import { favoriteArticleId } from "../../collections";
import { useOpenCollection } from "../../hooks/useOpenCollection";
import useRouter from "../../hooks/useRouter";
import {
  isEntry,
  isFeed,
  isTopic,
  isSite,
  type Feed,
  type Site,
  type Topic,
} from "../../types";
import { favoriteIcon } from "../collectionIcons";
import ExpandableList from "./ExpandableList";
import type { AddAction } from "./SidebarAddControl";
import css from "./FavoriteList.module.css";
import { useHideSidebarOnIos } from "./useHideSidebarOnIos";
import SidebarEntity from "./SidebarEntity";

import type { FavoriteTarget } from "../../favorites";
import MissingFavorite from "./MissingFavorite";

type FavoriteListProps = {
  missing?: FavoriteTarget[];
  hierarchy?: ResolvedFavoriteNode[];
  filter?: string;
  isExpanded?: boolean;
  favorites: ResolvedFavorite[];
  onClickHeader: () => void;
  /** What the context menu of the section header offers. */
  addActions?: AddAction[];
  onEditFeed?: (feed: Feed) => void;
  onEditTopic?: (topic: Topic) => void;
  onEditSite?: (site: Site) => void;
};

export default function FavoriteList({
  missing = [],
  hierarchy,
  filter = "",
  isExpanded = false,
  favorites,
  onClickHeader,
  addActions,
  onEditFeed,
  onEditTopic,
  onEditSite,
}: FavoriteListProps) {
  const { selectCollection, selectFavorite, state } = useRouter();
  const hideSidebar = useHideSidebarOnIos();
  const { collection, favoriteId } = useOpenCollection();
  const isOpen = (target: ResolvedFavorite) =>
    target.id === favoriteId && isEntry(target) === !!favoriteArticleId(state);
  const { countKind } = useCollectionFilter();
  const nodes =
    hierarchy ??
    projectFavoriteTree(
      [...favorites.map(favoriteReference), ...missing],
      favorites,
      countKind,
      () => false
    );
  const filtering = !!filter.trim() || !!countKind;

  function editAction({ target }: ResolvedFavoriteNode) {
    if (!target) return undefined;
    if (isSite(target))
      return (
        onEditSite && { label: "Site Settings…", run: () => onEditSite(target) }
      );
    if (isFeed(target))
      return (
        onEditFeed && { label: "Edit Feed…", run: () => onEditFeed(target) }
      );
    if (isTopic(target))
      return (
        onEditTopic && { label: "Edit Topic…", run: () => onEditTopic(target) }
      );
    return undefined;
  }

  return (
    <FavoriteTree
      nodes={nodes}
      filter={filter}
      editAction={editAction}
      openFolderId={collection?.__kind === "folder" ? collection.id : undefined}
      onOpenFolder={(folder) => {
        selectCollection(folder);
        hideSidebar();
      }}
      renderSection={(rows, header) => (
        <ExpandableList
          virtualized={false}
          section="favorites"
          className={css.FavoriteList}
          count={countFavorites(
            filtering
              ? filterFavoriteTree(
                  nodes,
                  filter,
                  countKind,
                  matchesPresentCount
                )
              : nodes
          )}
          label="Favorites"
          isExpanded={isExpanded}
          onClickHeader={onClickHeader}
          addActions={addActions}
          headerDropTarget={header}
        >
          {rows}
        </ExpandableList>
      )}
      renderTarget={(node, count) => {
        const favorite = node.target;
        if (favorite?.__kind === "smart-folder")
          return (
            <SidebarEntity
              collection={favorite}
              key={`smart-folder:${favorite.id}`}
              testId="smart-folder"
              icon={favoriteIcon(favorite)}
              selected={isOpen(favorite)}
              onSelectCollection={selectFavorite}
              renderSecondaryAction={
                favorite.unavailable
                  ? () => (
                      <span
                        data-testid="smart-folder-count-unavailable"
                        aria-label="Error: a saved Topic or Tag is unavailable"
                        role="img"
                      >
                        —
                      </span>
                    )
                  : () => count
              }
            />
          );
        return favorite ? (
          <SidebarEntity
            collection={favorite}
            testId={
              favorite.__kind === "history"
                ? `favorite:${favorite.id}`
                : undefined
            }
            key={`${favorite.__kind}:${favorite.id}`}
            icon={favoriteIcon(favorite)}
            selected={isOpen(favorite)}
            onSelectCollection={selectFavorite}
            renderSecondaryAction={isEntry(favorite) ? undefined : () => count}
          />
        ) : node.reference.type !== "group" ? (
          <MissingFavorite target={node.reference} />
        ) : null;
      }}
    />
  );
}
