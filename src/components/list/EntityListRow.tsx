import { ListItemButton, ListItemText } from "@mui/material";
import { isEntry, isPartialAnnotation, type ManagedEntity } from "../../types";
import cx from "../../utils/cx";
import EntityStatus from "../EntityStatus";
import Quotes from "../Quotes";
import css from "./EntityList.module.css";
import colorCss from "../../colors.module.css";

type RowProps = {
  entity: ManagedEntity;
  inTrash?: boolean;
  /** Closes the row before it is removed. */
  leaving?: boolean;
  selected: boolean;
  tabIndex: number;
  rowRef: React.Ref<HTMLDivElement>;
  onKeyDown: React.KeyboardEventHandler;
  onClick: () => void;
  /** Opens the context menu of the article, when it has one. */
  contextMenu?: React.HTMLAttributes<HTMLDivElement>;
};
export function EntityListRow({
  entity,
  inTrash,
  leaving,
  selected,
  tabIndex,
  rowRef,
  onKeyDown,
  onClick,
  contextMenu,
}: RowProps) {
  return (
    <div
      key={entity.id}
      className={cx(css.ListEntity, leaving && css.Leaving)}
      {...contextMenu}
    >
      <ListItemButton
        data-bookmark-color={isEntry(entity) ? (entity.color ?? "") : undefined}
        ref={rowRef}
        className={cx(
          css.ListItemButton,
          isEntry(entity) && css.ArticleItem,
          isEntry(entity) && entity.color && css.Bookmarked,
          isEntry(entity) && entity.color && colorCss[entity.color]
        )}
        selected={selected}
        tabIndex={tabIndex}
        onKeyDown={onKeyDown}
        onClick={onClick}
      >
        <ListItemText
          primary={
            <>
              <Quotes
                quoted={isPartialAnnotation(entity)}
                color={isPartialAnnotation(entity) ? entity.color : undefined}
              >
                {entity.title}
              </Quotes>
              {isEntry(entity) && entity.color && (
                <span className={css.ScreenReaderOnly}>
                  {` Bookmarked, ${entity.color[0].toUpperCase()}${entity.color.slice(1)}`}
                </span>
              )}
            </>
          }
          secondary={
            <>
              <EntityStatus entity={entity} showBookmark={false} />
              {inTrash && (
                <span
                  data-testid="article-in-trash"
                  className={css.TrashStatus}
                >
                  In Trash
                </span>
              )}
            </>
          }
          slotProps={{
            primary: { className: css.Primary },
            secondary: { className: css.Secondary },
          }}
        />
      </ListItemButton>
    </div>
  );
}
