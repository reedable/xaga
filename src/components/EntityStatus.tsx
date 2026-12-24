import { Circle } from "@mui/icons-material";
import { isEntry, type ManagedEntity } from "../types";
import cx from "../utils/cx";
import { Byline } from "./Byline";
import { StarIcon } from "./icons/StarIcon";
import colorCss from "../colors.module.css";
import css from "./EntityStatus.module.css";

interface EntityStatusProps {
  entity: ManagedEntity;
  showBookmark?: boolean;
}

export default function EntityStatus({
  entity,
  showBookmark = true,
}: EntityStatusProps) {
  return (
    <span className={css.EntityStatus}>
      {isEntry(entity) && entity.isUnread && (
        <Circle className={css.UnreadIcon} color="primary" />
      )}
      <Byline className={css.Byline} entity={entity} />
      {showBookmark && isEntry(entity) && entity.color && (
        <StarIcon
          filled
          className={cx(css.Bookmark, colorCss[entity.color])}
          data-testid="bookmark-icon"
        />
      )}
    </span>
  );
}
