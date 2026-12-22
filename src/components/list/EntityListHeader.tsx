import { useEmbeddingStartupState } from "../../hooks/useEmbeddingStartupState";
import { pinKey } from "../../pins";
import { type ShortcutNode } from "../../utils/projectPinTree";
import { Refresh, SettingsOutlined } from "@mui/icons-material";
import {
  Checkbox,
  Collapse,
  ListItemIcon,
  ListSubheader,
  MenuItem,
  Typography,
  type SelectChangeEvent,
} from "@mui/material";
import { useLayoutMotion } from "../../hooks/useLayoutMotion";
import { IconButton } from "../controls/IconButton";
import { SHORTCUTS, TRASH } from "../../Shortcuts";
import { isEntry, isTopic, type TopicSort } from "../../types";
import cx from "../../utils/cx";
import MissingShortcutsButton from "../sidebar/MissingShortcutsButton";
import SidebarToggle from "../sidebar/SidebarToggle";
import { TagActions } from "../TagActions";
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

import type { useEntityListData } from "./useEntityListData";

type HeaderProps = {
  data: ReturnType<typeof useEntityListData>;
  headerRef: React.Ref<HTMLDivElement>;
  readOnly: boolean;
  isSelectableHeader: boolean;
  handleEdit: (() => void) | undefined;
  /** The Edit button's name; a read-only Smart Folder offers only its criteria. */
  editLabel: string;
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
  handleEdit,
  editLabel,
  headerOpen,
  setHeaderOpen,
  headerValues,
  handleCollectionChange,
}: HeaderProps) {
  const indexing = useEmbeddingStartupState() !== "disabled";
  // The heading and the selector differ in height. One collapses as the other
  // expands, so the header changes height instead of jumping.
  const collapse = { ...useLayoutMotion(), unmountOnExit: true };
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
  const withIcon = (Icon: React.ElementType) => (
    <ListItemIcon>
      <Icon />
    </ListItemIcon>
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
            sx={{ pl: 4 + depth * 2 }}
          >
            {withIcon(node.target ? shortcutIcon(node.target) : MissingIcon)}
            {node.title}
          </MenuItem>,
        ];
      }
      const children = node.children.length
        ? shortcutOptions(node.children, depth + 1)
        : [
            <MenuItem key={`empty:${key}`} disabled sx={{ pl: 6 + depth * 2 }}>
              Empty
            </MenuItem>,
          ];
      return [
        <ListSubheader
          key={key}
          data-folder=""
          disableSticky
          sx={{ pl: 4 + depth * 2 }}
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
        <Collapse {...collapse} in={!isSelectableHeader}>
          <div className={css.HeadingRow} inert={isSelectableHeader}>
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

            {handleEdit && (
              <ToolbarCircleButton
                title={editLabel}
                aria-label={editLabel}
                className={css.EditButton}
                data-testid="edit-collection"
                onClick={handleEdit}
              >
                <SettingsOutlined fontSize="small" />
              </ToolbarCircleButton>
            )}
          </div>
        </Collapse>

        <Collapse {...collapse} in={isSelectableHeader}>
          <div className={css.HeadingControl} inert={!isSelectableHeader}>
            <ToolbarCapsule className={css.ButtonGroup}>
              {handleEdit && (
                <IconButton
                  title={editLabel}
                  aria-label={editLabel}
                  className={css.EditButton}
                  data-testid="edit-collection"
                  size="large"
                  onClick={handleEdit}
                >
                  <SettingsOutlined fontSize="small" />
                </IconButton>
              )}

              <span
                title={
                  readOnly && tagIds === undefined && !smartFolderId
                    ? "This library is read-only"
                    : "Refresh"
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
                  aria-label="Refresh collection"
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

            <Dropdown<string[]>
              className={css.CollectionSelect}
              MenuProps={{
                onKeyDownCapture: (event) => {
                  if (
                    event.key !== "Tab" ||
                    !event.currentTarget.contains(event.target as Node)
                  )
                    return;
                  const buttons = [
                    ...event.currentTarget.querySelectorAll<HTMLButtonElement>(
                      "[data-tag-action]"
                    ),
                  ];
                  const target = event.target as HTMLElement;
                  const current = buttons.indexOf(target as HTMLButtonElement);
                  const rowButton = target
                    .closest(".TagActionRow")
                    ?.querySelector<HTMLButtonElement>("[data-tag-action]");
                  const next =
                    current >= 0
                      ? buttons[current + (event.shiftKey ? -1 : 1)]
                      : event.shiftKey
                        ? undefined
                        : rowButton;
                  if (next) {
                    event.preventDefault();
                    event.stopPropagation();
                    next.focus();
                  }
                },
              }}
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
                "aria-label": "Browse collections and tags",
              }}
              onChange={handleCollectionChange}
            >
              {SHORTCUTS.map((s) => (
                <MenuItem key={s.id} value={s.id}>
                  {withIcon(s.id === TRASH.id ? TrashIcon : AllItemsIcon)}
                  <Typography component="span" variant="body2">
                    {s.title}
                  </Typography>
                </MenuItem>
              ))}
              {indexing && <ListSubheader>Favorites</ListSubheader>}
              {historyPeriod &&
                !historyOptions.some(({ id }) => id === selectedScope.id) && (
                  <MenuItem value={selectedScope.id} sx={{ pl: 4 }}>
                    {withIcon(HistoryIcon)}
                    {selectedScope.title}
                  </MenuItem>
                )}
              {historyOptions.map(({ id, title }) => (
                <MenuItem key={id} value={id} sx={{ pl: 4 }}>
                  {withIcon(HistoryIcon)}
                  {title}
                </MenuItem>
              ))}
              {indexing && shortcutOptions(shortcutHierarchy)}
              {articleScopeId &&
                !articleOptions.some(
                  (entry) => entry.id === articleScopeId
                ) && (
                  <MenuItem
                    value={`article:${articleScopeId}`}
                    disabled
                    sx={{ pl: 4 }}
                  >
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
                      sx={{ pl: 4 }}
                    >
                      {withIcon(ArticleIcon)}
                      <Typography component="span" variant="body2">
                        {entry.title}
                      </Typography>
                    </MenuItem>
                  ))}
              {indexing && topics.length > 0 && (
                <ListSubheader>Topics</ListSubheader>
              )}
              {indexing &&
                topics.map((t) => (
                  <MenuItem key={t.id} value={t.id} sx={{ pl: 4 }}>
                    {withIcon(TopicIcon)}
                    <Typography component="span" variant="body2">
                      {t.title}
                    </Typography>
                  </MenuItem>
                ))}
              {feeds.length > 0 && <ListSubheader>Feeds</ListSubheader>}
              {feeds.map((f) => (
                <MenuItem key={f.id} value={f.id} sx={{ pl: 4 }}>
                  {withIcon(FeedIcon)}
                  <Typography component="span" variant="body2">
                    {f.title}
                  </Typography>
                </MenuItem>
              ))}
              {indexing && <ListSubheader>Tags</ListSubheader>}
              {indexing && (
                <MenuItem value="tags:all" sx={{ pl: 4 }}>
                  {withIcon(TagIcon)}
                  All items (Tags)
                </MenuItem>
              )}
              {indexing &&
                tagOptions.map((tag) => (
                  <MenuItem
                    className="TagActionRow"
                    key={`tag:${tag.id}`}
                    value={`tag:${tag.id}`}
                    sx={{ pl: 3 }}
                  >
                    <Checkbox
                      checked={tagIds?.includes(tag.id) ?? false}
                      tabIndex={-1}
                      slotProps={{ input: { "aria-hidden": true } }}
                    />
                    <Typography
                      component="span"
                      variant="body2"
                      sx={{ flexGrow: 1 }}
                    >
                      {tag.name}
                      {deleting.includes(tag.id)
                        ? " — Deleting…"
                        : merging.some((merge) => merge.survivorId === tag.id)
                          ? " — Merging…"
                          : renaming.includes(tag.id)
                            ? " — Renaming…"
                            : ""}
                    </Typography>
                    {tags.some((entity) => entity.id === tag.id) && (
                      <TagActions tag={tag} />
                    )}
                  </MenuItem>
                ))}
              {indexing && siteOptions.length > 0 && (
                <ListSubheader>Sites</ListSubheader>
              )}
              {indexing &&
                siteOptions.map((site) => (
                  <MenuItem key={site.id} value={site.id} sx={{ pl: 4 }}>
                    {withIcon(SiteIcon)}
                    <Typography component="span" variant="body2">
                      {site.title}
                    </Typography>
                  </MenuItem>
                ))}
            </Dropdown>
            {indexing && <MissingShortcutsButton targets={missingPins} />}
          </div>
        </Collapse>
      </div>

      {(isTopic(selectedScope) || data.topicId) && (
        <div className={css.SortSelect}>
          <Dropdown<TopicSort>
            compact
            fullWidth
            SelectDisplayProps={{
              "aria-label": "Topic sort",
              "aria-describedby": !semanticReady
                ? "topic-sort-availability"
                : undefined,
            }}
            disabled={!semanticReady}
            value={topicSort}
            onChange={(e) => setTopicSort(e.target.value as TopicSort)}
          >
            <MenuItem value="similarity">Sort by most relevant</MenuItem>
            <MenuItem value="timestamp">Sort by most recent</MenuItem>
          </Dropdown>
          {!semanticReady && (
            <Typography id="topic-sort-availability" variant="caption">
              {initializing
                ? "Relevance ranking is initializing."
                : "Relevance ranking is unavailable."}
            </Typography>
          )}
        </div>
      )}
    </div>
  );
}
