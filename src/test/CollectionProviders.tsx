import type { ReactNode } from "react";
import type { Tag, TagMerge } from "../domain";
import { favoriteTargets, type FavoriteNode } from "../favorites";
import { FavoritesContext } from "../providers/FavoritesContext";
import FeedsContext, { type FeedsContextType } from "../providers/FeedsContext";
import {
  HistoryNavigationContext,
  type HistoryNavigation,
} from "../providers/HistoryNavigationContext";
import SitesContext from "../providers/SitesContext";
import { SmartFoldersContext } from "../providers/SmartFoldersContext";
import { TagsContext } from "../providers/TagsContext";
import TopicsContext, {
  type TopicsContextType,
} from "../providers/TopicsContext";
import type { SmartFolder } from "../smartFolders";
import type { Feed, Site, Topic } from "../types";

/** The lists that a route can open something from. `false` marks one that is loading. */
export type Lists = {
  favorites?: FavoriteNode[] | false;
  feeds?: Feed[] | false;
  topics?: Topic[] | false;
  sites?: Site[] | false;
  sitesFailed?: boolean;
  favoriteSites?: Site[];
  tags?: Tag[] | false;
  merging?: TagMerge[];
  folders?: SmartFolder[] | false;
  /** Undefined when History is off. */
  years?: number[] | false;
};

export function CollectionProviders({
  children,
  lists,
}: {
  children: ReactNode;
  lists: Lists;
}) {
  const loaded = <T,>(list: T[] | false | undefined) => ({
    list: list || [],
    hasLoaded: list !== false,
  });
  const favorites = loaded(lists.favorites);
  const feeds = loaded(lists.feeds);
  const topics = loaded(lists.topics);
  const sites = loaded(lists.sites);
  const tags = loaded(lists.tags);
  const folders = loaded(lists.folders);
  return (
    <FavoritesContext.Provider
      value={{
        favorites: favoriteTargets(favorites.list),
        tree: favorites.list,
        hasLoaded: favorites.hasLoaded,
        organizeFavorites: async () => {},
        setFavorite: async () => {},
      }}
    >
      <FeedsContext.Provider
        value={
          {
            feeds: feeds.list,
            hasLoaded: feeds.hasLoaded,
          } as Partial<FeedsContextType> as FeedsContextType
        }
      >
        <TopicsContext.Provider
          value={
            {
              topics: topics.list,
              hasLoaded: topics.hasLoaded,
            } as Partial<TopicsContextType> as TopicsContextType
          }
        >
          <SitesContext.Provider
            value={{
              sites: sites.list,
              hasLoaded: sites.hasLoaded,
              failed: lists.sitesFailed,
              favoriteSites: lists.favoriteSites,
              refreshSites: async () => {},
            }}
          >
            <TagsContext.Provider
              value={{
                tags: tags.list,
                hasLoaded: tags.hasLoaded,
                unreadCount: null,
                merging: lists.merging,
              }}
            >
              <SmartFoldersContext.Provider
                value={{
                  folders: folders.list,
                  hasLoaded: folders.hasLoaded,
                  status: new Map(),
                  editing: undefined,
                  setEditing: () => {},
                  editSmartFolder: async () => {},
                }}
              >
                <HistoryNavigationContext.Provider
                  value={
                    {
                      enabled: lists.years !== undefined,
                      years: lists.years || undefined,
                    } as Partial<HistoryNavigation> as HistoryNavigation
                  }
                >
                  {children}
                </HistoryNavigationContext.Provider>
              </SmartFoldersContext.Provider>
            </TagsContext.Provider>
          </SitesContext.Provider>
        </TopicsContext.Provider>
      </FeedsContext.Provider>
    </FavoritesContext.Provider>
  );
}
