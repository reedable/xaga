import {
  ErrorOutlined,
  Feed,
  Newspaper,
  RssFeed,
  WarningAmberOutlined,
} from "@mui/icons-material";
import type { ElementType } from "react";
import { isEntry, isFeed, isSite, isTopic } from "../types";
import { ClockIcon } from "./icons/ClockIcon";
import { GlobeIcon } from "./icons/GlobeIcon";
import { FolderIcon, SmartFolderIcon } from "./icons/FolderIcons";
import { TagIcon } from "./icons/TagIcon";
import { TrashSymbol } from "./icons/TrashSymbol";
import type { ShortcutTarget } from "../utils/projectPinTree";

/** The icon of each kind of collection, shared by the Sidebar and the
 *  collection dropdown so a collection looks the same in both. */
export { FolderIcon, TagIcon };
export const AllItemsIcon = Newspaper;
export const ArticleIcon = Newspaper;
export const FeedIcon = RssFeed;
export const HistoryIcon = ClockIcon;
export const MissingIcon = WarningAmberOutlined;
export const SiteIcon = GlobeIcon;
export const TopicIcon = Feed;
export const TrashIcon = TrashSymbol;

export function shortcutIcon(target: ShortcutTarget): ElementType {
  if (target.__kind === "smart-folder")
    return target.unavailable ? ErrorOutlined : SmartFolderIcon;
  if (target.__kind === "history") return HistoryIcon;
  if (target.__kind === "tag") return TagIcon;
  if (isSite(target)) return SiteIcon;
  if (isFeed(target)) return FeedIcon;
  if (isTopic(target)) return TopicIcon;
  if (isEntry(target)) return ArticleIcon;
  return FolderIcon;
}
