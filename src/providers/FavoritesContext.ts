import { createContext, useContext } from "react";
import type {
  FavoriteTarget,
  FavoriteNode,
  FavoriteEdit,
  FavoritePlacement,
} from "../favorites";
export const FavoritesContext = createContext<{
  favorites: FavoriteTarget[];
  tree: FavoriteNode[];
  hasLoaded?: boolean;
  organizeFavorites: (edit: FavoriteEdit) => Promise<void>;
  refreshFavorites?: () => Promise<void>;
  setFavorite: (
    target: FavoriteTarget,
    favorited: boolean,
    placement?: FavoritePlacement
  ) => Promise<void>;
} | null>(null);
export function useFavorites() {
  const context = useContext(FavoritesContext);
  if (!context) throw new Error("useFavorites requires FavoritesProvider");
  return context;
}
