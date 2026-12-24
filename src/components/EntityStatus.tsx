import { CircleIcon } from "./icons/CircleIcon";
import { isEntry, type ManagedEntity } from "../types";
import cx from "../utils/cx";
import { Byline } from "./Byline";
import { BookmarkIcon } from "./icons/BookmarkIcon";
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
        <CircleIcon
          filled
          className={css.UnreadIcon}
          data-testid="unread-icon"
        />
      )}
      <Byline className={css.Byline} entity={entity} />
      {showBookmark && isEntry(entity) && entity.color && (
        <BookmarkIcon
          filled
          className={cx(css.Bookmark, colorCss[entity.color])}
          data-testid="bookmark-icon"
        />
      )}
    </span>
  );
}
