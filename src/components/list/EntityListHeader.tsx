import { useState } from "react";
import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { pinKey } from "../../pins";
import { type ShortcutNode } from "../../utils/projectPinTree";
import { Refresh, SettingsOutlined } from "@mui/icons-material";
import {
  Collapse,
  Fade,
  ListItemIcon,
  ListSubheader,
  MenuItem,
  Typography,
  type SelectChangeEvent,
} from "@mui/material";
import { useLayoutMotion } from "../../hooks/useLayoutMotion";
import { IconButton } from "../controls/IconButton";
import { SHORTCUTS, TRASH } from "../../Shortcuts";
import { isEntry, isTopic } from "../../types";
import cx from "../../utils/cx";
import MissingShortcutsButton from "../sidebar/MissingShortcutsButton";
import SidebarAddControl, {
  type AddActions,
} from "../sidebar/SidebarAddControl";
import SidebarToggle from "../sidebar/SidebarToggle";
import { TagActions } from "../TagActions";
import { useRowContextMenu } from "../sidebar/useRowContextMenu";
import {
  AllItemsIcon,
  ArticleIcon,
  FeedIcon,
  HistoryIcon,
  MissingIcon,
  SiteIcon,
  TagIcon,
  TopicIcon,
  TrashIcon,
  shortcutIcon,
} from "../collectionIcons";
import Dropdown from "../Dropdown";
import { ToolbarCapsule, ToolbarCircleButton } from "../ToolbarControls";
import css from "./EntityList.module.css";
import TopicSortButton from "./TopicSortButton";

import type { useEntityListData } from "./useEntityListData";

/** Sets an option apart as the contents of a folder, one level per folder. */
const indent = (depth: number) =>
  ({ "--menu-indent": `${depth}rem` }) as React.CSSProperties;

type HeaderProps = {
  data: ReturnType<typeof useEntityListData>;
  headerRef: React.Ref<HTMLDivElement>;
  readOnly: boolean;
  isSelectableHeader: boolean;
  addActions: AddActions;
  /** The Edit button's name and action; none when nothing can be edited. */
  edit: { label: string; run: () => void } | undefined;
  headerOpen: boolean;
  setHeaderOpen: (open: boolean) => void;
  headerValues: string[];
  handleCollectionChange: (event: SelectChangeEvent<string[]>) => void;
};

export function EntityListHeader({
  data,
  headerRef,
  readOnly,
  isSelectableHeader,
  addActions,
  edit,
  headerOpen,
  setHeaderOpen,
  headerValues,
  handleCollectionChange,
}: HeaderProps) {
  const indexing = useEmbeddingStartupState() !== "disabled";
  // The library's buttons and the selector take the Sidebar's place, so they open
  // and close with it. The collection's buttons stay at the end of the row.
  const motion = useLayoutMotion();
  const collapse = { ...motion, unmountOnExit: true };
  // A header that starts without the Sidebar shows its buttons at once.
  const [initiallySelectable] = useState(isSelectableHeader);
  const [toggled, setToggled] = useState(false);
  if (!toggled && isSelectableHeader !== initiallySelectable) setToggled(true);
  const {
    selectedScope,
    tagIds,
    smartFolderId,
    refreshSpin,
    loadingFeeds,
    handleRefresh,
    shortcutHierarchy,
    articleScopeId,
    articleOptions,
    shortcutTargets,
    topics,
    feeds,
    tagOptions,
    deleting,
    merging,
    renaming,
    tags,
    siteOptions,
    missingPins,
    historyPeriod,
    historyOptions,
    topicSort,
    setTopicSort,
    initializing,
    semanticReady,
  } = data;
  type TagOption = (typeof tagOptions)[number];
  const tagMenu = useRowContextMenu<TagOption>();
  // The menu's dialogs outlive the menu itself, so keep the tag they act on.
  const [menuTag, setMenuTag] = useState<TagOption>();
  if (tagMenu.opened && tagMenu.opened.value !== menuTag)
    setMenuTag(tagMenu.opened.value);
  const withIcon = (Icon: React.ElementType) => (
    <ListItemIcon>
      <Icon />
    </ListItemIcon>
  );

  const sortButton = (isTopic(selectedScope) || data.topicId) && (
    <TopicSortButton
      className={css.SortButton}
      value={topicSort}
      onChange={setTopicSort}
      relevanceUnavailable={
        semanticReady
          ? undefined
          : initializing
            ? "Relevance ranking is initializing."
            : "Relevance ranking is unavailable."
      }
    />
  );

  // What acts on the open collection. The circle draws its own fill.
  const collectionButtons = sortButton ? (
    <ToolbarCapsule className={css.CollectionButtons}>
      {sortButton}
      {edit && (
        <IconButton
          title={edit.label}
          aria-label={edit.label}
          className={css.EditButton}
          data-testid="edit-collection"
          size="large"
          onClick={edit.run}
        >
          <SettingsOutlined fontSize="small" />
        </IconButton>
      )}
    </ToolbarCapsule>
  ) : (
    edit && (
      <ToolbarCircleButton
        title={edit.label}
        aria-label={edit.label}
        className={css.EditButton}
        data-testid="edit-collection"
        onClick={edit.run}
      >
        <SettingsOutlined fontSize="small" />
      </ToolbarCircleButton>
    )
  );

  function shortcutOptions(
    nodes: ShortcutNode[],
    depth = 0
  ): React.ReactNode[] {
    return nodes.flatMap((node): React.ReactNode[] => {
      const key = pinKey(node.reference);
      if (!node.children) {
        return [
          <MenuItem
            key={`pin:${key}`}
            value={`pin:${key}`}
            disabled={!node.target}
            style={indent(depth)}
          >
            {withIcon(node.target ? shortcutIcon(node.target) : MissingIcon)}
            {node.title}
          </MenuItem>,
        ];
      }
      const children = node.children.length
        ? shortcutOptions(node.children, depth + 1)
        : [
            <MenuItem key={`empty:${key}`} disabled style={indent(depth + 1)}>
              No favorites in folder
            </MenuItem>,
          ];
      return [
        <ListSubheader
          key={key}
          data-folder=""
          disableSticky
          style={indent(depth)}
        >
          {node.title}
        </ListSubheader>,
        ...children,
      ];
    });
  }

  return (
    <div
      ref={headerRef}
      className={css.Header}
      tabIndex={-1}
      data-testid="entity-list-header"
    >
      <div className={cx(css.HeadingWrapper)}>
        <div className={css.HeadingRow}>
          <div className={css.HeadingSpace}>
            <Fade {...collapse} in={!isSelectableHeader}>
              <Typography
                data-testid="all-items"
                className={css.Heading}
                component="div"
                color="text.secondary"
                variant="overline"
                sx={{ userSelect: "none" }}
              >
                {selectedScope?.title ?? "All items"}
              </Typography>
            </Fade>
          </div>

          <Collapse
            {...collapse}
            orientation="horizontal"
            in={isSelectableHeader}
          >
            <Fade {...motion} appear={toggled} in={isSelectableHeader}>
              <div
                className={cx(collectionButtons && css.BeforeCollection)}
                inert={!isSelectableHeader}
              >
                <ToolbarCapsule className={css.ButtonGroup}>
                  <SidebarAddControl
                    className={css.AddButton}
                    actions={addActions}
                  />

                  <span
                    title={
                      readOnly && tagIds === undefined && !smartFolderId
                        ? "This library is read-only"
                        : "Refresh library"
                    }
                    className={css.RefreshControl}
                  >
                    <IconButton
                      className={cx(
                        css.RefreshButton,
                        refreshSpin && css.RefreshLoading
                      )}
                      size="large"
                      data-testid="refresh-collection"
                      aria-label="Refresh library"
                      disabled={
                        tagIds === undefined &&
                        ((readOnly && !smartFolderId) ||
                          refreshSpin ||
                          loadingFeeds)
                      }
                      onClick={handleRefresh}
                    >
                      <Refresh fontSize="small" />
                    </IconButton>
                  </span>

                  <SidebarToggle className={css.ToggleButton} />
                </ToolbarCapsule>
              </div>
            </Fade>
          </Collapse>

          {collectionButtons}
        </div>

        <Collapse {...collapse} in={isSelectableHeader}>
          <div className={css.HeadingControl} inert={!isSelectableHeader}>
            <Dropdown<string[]>
              large
              className={css.CollectionSelect}
              multiple
              open={headerOpen}
              onOpen={() => setHeaderOpen(true)}
              onClose={() => setHeaderOpen(false)}
              value={headerValues}
              renderValue={() => selectedScope.title}
              SelectDisplayProps={{
                role: "combobox",
                ...{ "data-testid": "collection-selector" },
              }}
              inputProps={{
                "aria-label": "Browse collections",
              }}
              onChange={handleCollectionChange}
            >
              {SHORTCUTS.map((s) => (
                <MenuItem key={s.id} value={s.id}>
                  {withIcon(s.id === TRASH.id ? TrashIcon : AllItemsIcon)}
                  <span>{s.title}</span>
                </MenuItem>
              ))}
              {indexing && <ListSubheader>Favorites</ListSubheader>}
              {historyPeriod &&
                !historyOptions.some(({ id }) => id === selectedScope.id) && (
                  <MenuItem value={selectedScope.id}>
                    {withIcon(HistoryIcon)}
                    {selectedScope.title}
                  </MenuItem>
                )}
              {historyOptions.map(({ id, title }) => (
                <MenuItem key={id} value={id}>
                  {withIcon(HistoryIcon)}
                  {title}
                </MenuItem>
              ))}
              {indexing && shortcutOptions(shortcutHierarchy)}
              {articleScopeId &&
                !articleOptions.some(
                  (entry) => entry.id === articleScopeId
                ) && (
                  <MenuItem value={`article:${articleScopeId}`} disabled>
                    Loading article…
                  </MenuItem>
                )}
              {indexing &&
                articleOptions
                  .filter(
                    (entry) =>
                      !shortcutTargets.some(
                        (target) => isEntry(target) && target.id === entry.id
                      )
                  )
                  .map((entry) => (
                    <MenuItem
                      key={`article:${entry.id}`}
                      value={`article:${entry.id}`}
                    >
                      {withIcon(ArticleIcon)}
                      <span>{entry.title}</span>
                    </MenuItem>
                  ))}
              {indexing && topics.length > 0 && (
                <ListSubheader>Topics</ListSubheader>
              )}
              {indexing &&
                topics.map((t) => (
                  <MenuItem key={t.id} value={t.id}>
                    {withIcon(TopicIcon)}
                    <span>{t.title}</span>
                  </MenuItem>
                ))}
              {feeds.length > 0 && <ListSubheader>Feeds</ListSubheader>}
              {feeds.map((f) => (
                <MenuItem key={f.id} value={f.id}>
                  {withIcon(FeedIcon)}
                  <span>{f.title}</span>
                </MenuItem>
              ))}
              {indexing && <ListSubheader>Tags</ListSubheader>}
              {indexing && (
                <MenuItem value="tags:all">
                  {withIcon(TagIcon)}
                  All items (Tags)
                </MenuItem>
              )}
              {indexing &&
                tagOptions.map((tag) => (
                  <MenuItem
                    key={`tag:${tag.id}`}
                    {...tagMenu.bind(
                      tag,
                      !tags.some((entity) => entity.id === tag.id)
                    )}
                    value={`tag:${tag.id}`}
                  >
                    {withIcon(TagIcon)}
                    <span>
                      {tag.title}
                      {deleting.includes(tag.id)
                        ? " — Deleting…"
                        : merging.some((merge) => merge.survivorId === tag.id)
                          ? " — Merging…"
                          : renaming.includes(tag.id)
                            ? " — Renaming…"
                            : ""}
                    </span>
                  </MenuItem>
                ))}
              {indexing && siteOptions.length > 0 && (
                <ListSubheader>Sites</ListSubheader>
              )}
              {indexing &&
                siteOptions.map((site) => (
                  <MenuItem key={site.id} value={site.id}>
                    {withIcon(SiteIcon)}
                    <span>{site.title}</span>
                  </MenuItem>
                ))}
            </Dropdown>
            {menuTag && (
              <TagActions key={menuTag.id} tag={menuTag} rowMenu={tagMenu} />
            )}
            {indexing && <MissingShortcutsButton targets={missingPins} />}
          </div>
        </Collapse>
      </div>
    </div>
  );
}
