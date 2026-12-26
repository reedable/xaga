import type { ElementType } from "react";
import { isEntry, isFeed, isSite, isTopic } from "../types";
import { CategoriesIcon } from "./icons/CategoriesIcon";
import { ClockIcon } from "./icons/ClockIcon";
import { GlobeIcon } from "./icons/GlobeIcon";
import { ImportIcon } from "./icons/ImportIcon";
import { FolderIcon, SmartFolderIcon } from "./icons/FolderIcons";
import { PageIcon, PagesIcon } from "./icons/PageIcons";
import { RssIcon } from "./icons/RssIcon";
import { TagIcon } from "./icons/TagIcon";
import { TrashSymbol } from "./icons/TrashSymbol";
import { WarningCircleIcon, WarningTriangleIcon } from "./icons/WarningIcons";
import type { ResolvedFavorite } from "../utils/projectFavoriteTree";

/** The icon of each kind of collection, shared by the Sidebar and the
 *  collection dropdown so a collection looks the same in both. */
export { FolderIcon, TagIcon };
export const AllItemsIcon = PagesIcon;
export const ArticleIcon = PageIcon;
export const FeedIcon = RssIcon;
export const HistoryIcon = ClockIcon;
export const ImportedIcon = ImportIcon;
export const MissingIcon = WarningTriangleIcon;
export const SiteIcon = GlobeIcon;
export const TopicIcon = CategoriesIcon;
export const TrashIcon = TrashSymbol;

export function favoriteIcon(target: ResolvedFavorite): ElementType {
  if (target.__kind === "smart-folder")
    return target.unavailable ? WarningCircleIcon : SmartFolderIcon;
  if (target.__kind === "history") return HistoryIcon;
  if (target.__kind === "tag") return TagIcon;
  if (isSite(target)) return SiteIcon;
  if (isFeed(target)) return FeedIcon;
  if (isTopic(target)) return TopicIcon;
  if (isEntry(target)) return ArticleIcon;
  return FolderIcon;
}
