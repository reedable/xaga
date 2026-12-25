import { useContext } from "react";
import { favoriteKey, type FavoriteTarget } from "../../favorites";
import { FavoritesContext } from "../../providers/FavoritesContext";

/** Whether the favorite dialog will add the collection or move it, as the
 *  menu item that opens the dialog and as the dialog's heading. */
export function useFavoriteLabel(name: string, target: FavoriteTarget) {
  const favorites = useContext(FavoritesContext)?.favorites;
  return favorites?.some(
    (favorite) => favoriteKey(favorite) === favoriteKey(target)
  )
    ? { action: "Move in Favorites…", heading: `Move “${name}” in Favorites` }
    : { action: "Add to Favorites…", heading: `Add “${name}” to Favorites` };
}
