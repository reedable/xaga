import { MissingIcon } from "../collectionIcons";
import {
  ListItem,
  ListItemButton,
  ListItemIcon,
  ListItemText,
} from "@mui/material";
import { useContext, useState } from "react";
import type { FavoriteTarget } from "../../favorites";
import SitesContext from "../../providers/SitesContext";
import TopicsContext from "../../providers/TopicsContext";
import FeedsContext from "../../providers/FeedsContext";
import MissingFavoriteDialog from "./MissingFavoriteDialog";
import css from "./FavoriteList.module.css";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import itemCss from "./SidebarEntity.module.css";

export default function MissingFavorite({
  target,
}: {
  target: FavoriteTarget;
}) {
  const [open, setOpen] = useState(false);
  const topics = useContext(TopicsContext);
  const sites = useContext(SitesContext);
  const feeds = useContext(FeedsContext);
  const smartFolders = useSmartFolders();
  const tags = useContext(TagsContext);
  const pending =
    target.type === "site"
      ? sites?.hasLoaded === false
      : target.type === "smart-folder"
        ? !smartFolders.hasLoaded
        : target.type === "tag"
          ? tags?.hasLoaded === false
          : target.type === "topic"
            ? topics?.hasLoaded === false
            : target.type === "feed" && feeds?.hasLoaded === false;
  if (pending) {
    return (
      <ListItem
        aria-label="Loading favorite"
        aria-busy="true"
        className={css.SkeletonRow}
      >
        <span aria-hidden="true" className={css.SkeletonIcon} />
        <span aria-hidden="true" className={css.SkeletonTitle} />
      </ListItem>
    );
  }
  return (
    <>
      <ListItem disablePadding>
        <ListItemButton
          data-testid="unavailable-favorite"
          onClick={() => setOpen(true)}
        >
          <ListItemIcon className={itemCss.ListItemIcon}>
            <MissingIcon className={itemCss.Icon} />
          </ListItemIcon>
          <ListItemText
            primary="Favorite Unavailable"
            slotProps={{ primary: { className: itemCss.ListItemTextPrimary } }}
          />
        </ListItemButton>
      </ListItem>
      <MissingFavoriteDialog
        target={target}
        open={open}
        onClose={() => setOpen(false)}
      />
    </>
  );
}
