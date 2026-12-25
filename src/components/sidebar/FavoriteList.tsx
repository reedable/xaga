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
  const { selectNavigationTarget, state } = useRouter();
  const {
    feedId,
    topicId,
    articleScopeId,
    siteHostname,
    historyPeriod,
    smartFolderId,
    tagIds,
  } = state;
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
    <ExpandableList
      virtualized={false}
      section="favorites"
      className={css.FavoriteList}
      count={countFavorites(
        filtering ? filterFavoriteTree(nodes, filter, countKind) : nodes
      )}
      label="Favorites"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      addActions={addActions}
    >
      <FavoriteTree
        nodes={nodes}
        filter={filter}
        editAction={editAction}
        renderTarget={(node, count) => {
          const favorite = node.target;
          if (favorite?.__kind === "smart-folder")
            return (
              <SidebarEntity
                collection={favorite}
                key={`smart-folder:${favorite.id}`}
                testId="smart-folder"
                icon={favoriteIcon(favorite)}
                selected={smartFolderId === favorite.id}
                onSelectCollection={selectNavigationTarget}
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
              key={`${isEntry(favorite) ? "entry" : isFeed(favorite) ? "feed" : isSite(favorite) ? "site" : favorite.__kind === "tag" ? "tag" : "topic"}:${favorite.id}`}
              icon={favoriteIcon(favorite)}
              selected={
                favorite.__kind === "history"
                  ? JSON.stringify(favorite.historyPeriod) ===
                    JSON.stringify(historyPeriod)
                  : favorite.__kind === "tag"
                    ? tagIds?.length === 1 && tagIds[0] === favorite.id
                    : isSite(favorite)
                      ? siteHostname === favorite.id
                      : isFeed(favorite)
                        ? feedId === favorite.id
                        : isTopic(favorite)
                          ? topicId === favorite.id
                          : isEntry(favorite) && articleScopeId === favorite.id
              }
              onSelectCollection={selectNavigationTarget}
              renderSecondaryAction={
                isEntry(favorite) ? undefined : () => count
              }
            />
          ) : node.reference.type !== "group" ? (
            <MissingFavorite target={node.reference} />
          ) : null;
        }}
      />
    </ExpandableList>
  );
}
