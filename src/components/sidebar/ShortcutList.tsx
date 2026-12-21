import {
  ErrorOutlined as UnavailableIcon,
  SavedSearch as SmartIcon,
  Feed as FeedIcon,
  FolderOutlined,
  History,
  Newspaper,
  Language,
  LocalOffer as TagIcon,
  RssFeed,
} from "@mui/icons-material";
import {
  IconButton,
  Menu,
  MenuItem,
  Tooltip,
  useMediaQuery,
} from "@mui/material";
import { useState } from "react";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import ShortcutTree from "./ShortcutTree";
import {
  countShortcuts,
  filterPinTree,
  projectPinTree,
  shortcutReference,
  type ShortcutNode,
  type ShortcutTarget,
} from "../../utils/projectPinTree";
import useAbortController from "../../hooks/useAbortController";
import { useFeeds } from "../../hooks/useFeeds";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import useRouter from "../../hooks/useRouter";
import {
  isEntry,
  isFeed,
  isTopic,
  isSite,
  type Feed,
  type Site,
  type Topic,
} from "../../types";
import ExpandableList from "./ExpandableList";
import css from "./ShortcutList.module.css";
import HeaderAddIcon from "./HeaderAddIcon";
import SidebarEntity from "./SidebarEntity";

import type { PinTarget } from "../../pins";
import MissingShortcut from "./MissingShortcut";

type ShortcutListProps = {
  missing?: PinTarget[];
  hierarchy?: ShortcutNode[];
  filter?: string;
  isExpanded?: boolean;
  shortcuts: ShortcutTarget[];
  onClickHeader: () => void;
  onEditFeed?: (feed: Feed) => void;
  onEditTopic?: (topic: Topic) => void;
  onEditSite?: (site: Site) => void;
};

export default function ShortcutList({
  missing = [],
  hierarchy,
  filter = "",
  isExpanded = false,
  shortcuts,
  onClickHeader,
  onEditFeed,
  onEditTopic,
  onEditSite,
}: ShortcutListProps) {
  const [createRequest, setCreateRequest] = useState(0);
  const [createMenu, setCreateMenu] = useState<HTMLElement | null>(null);
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const { setEditing } = useSmartFolders();
  const readOnly = useLibraryReadOnly();
  const { selectShortcutTarget, state } = useRouter();
  const {
    feedId,
    topicId,
    articleScopeId,
    siteHostname,
    historyPeriod,
    smartFolderId,
    tagIds,
  } = state;
  const [, abortControllerRef] = useAbortController();
  const { loadingFeedIds } = useFeeds(abortControllerRef);
  const { countKind } = useCollectionFilter();
  const nodes =
    hierarchy ??
    projectPinTree(
      [...shortcuts.map(shortcutReference), ...missing],
      shortcuts,
      countKind,
      () => false
    );
  const filtering = !!filter.trim() || !!countKind;

  function editAction({ target }: ShortcutNode) {
    if (!target) return undefined;
    if (isSite(target))
      return (
        onEditSite && { label: "Edit Site", run: () => onEditSite(target) }
      );
    if (isFeed(target))
      return (
        onEditFeed && { label: "Edit Feed", run: () => onEditFeed(target) }
      );
    if (isTopic(target))
      return (
        onEditTopic && { label: "Edit Topic", run: () => onEditTopic(target) }
      );
    return undefined;
  }

  return (
    <ExpandableList
      virtualized={false}
      section="shortcuts"
      className={css.ShortcutList}
      count={countShortcuts(
        filtering ? filterPinTree(nodes, filter, countKind) : nodes
      )}
      total={filtering ? countShortcuts(nodes) : undefined}
      label="Favorites"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      renderHeaderAction={() => (
        <Tooltip title="Add folder">
          <span>
            <IconButton
              data-testid="add-shortcut-group"
              aria-label="Add folder or Smart Folder"
              aria-haspopup="menu"
              size="small"
              disabled={readOnly}
              onClick={(event) => {
                event.stopPropagation();
                setCreateMenu(event.currentTarget);
              }}
            >
              <HeaderAddIcon />
            </IconButton>
          </span>
        </Tooltip>
      )}
    >
      <Menu
        anchorEl={createMenu}
        open={!!createMenu}
        transitionDuration={animate ? "auto" : 0}
        onClose={() => setCreateMenu(null)}
      >
        <MenuItem
          data-testid="create-folder"
          onClick={() => {
            setCreateMenu(null);
            setCreateRequest((value) => value + 1);
            if (!isExpanded) onClickHeader();
          }}
        >
          Folder
        </MenuItem>
        <MenuItem
          data-testid="create-smart-folder"
          onClick={() => {
            setCreateMenu(null);
            setEditing(null);
            if (!isExpanded) onClickHeader();
          }}
        >
          Smart Folder
        </MenuItem>
      </Menu>
      <ShortcutTree
        nodes={nodes}
        filter={filter}
        createRequest={createRequest}
        editAction={editAction}
        renderTarget={(node, count) => {
          const shortcut = node.target;
          if (shortcut?.__kind === "smart-folder")
            return (
              <SidebarEntity
                collection={shortcut}
                key={`smart-folder:${shortcut.id}`}
                testId="smart-folder"
                icon={shortcut.unavailable ? UnavailableIcon : SmartIcon}
                selected={smartFolderId === shortcut.id}
                onSelectCollection={selectShortcutTarget}
                renderSecondaryAction={
                  shortcut.unavailable
                    ? () => (
                        <span
                          data-testid="smart-folder-count-unavailable"
                          aria-label="Error: a saved Topic or Tag is unavailable"
                          role="img"
                        >
                          —
                        </span>
                      )
                    : () => count
                }
              />
            );
          return shortcut ? (
            <SidebarEntity
              collection={shortcut}
              testId={
                shortcut.__kind === "history"
                  ? `shortcut:${shortcut.id}`
                  : undefined
              }
              key={`${isEntry(shortcut) ? "entry" : isFeed(shortcut) ? "feed" : isSite(shortcut) ? "site" : shortcut.__kind === "tag" ? "tag" : "topic"}:${shortcut.id}`}
              icon={
                shortcut.__kind === "history"
                  ? History
                  : shortcut.__kind === "tag"
                    ? TagIcon
                    : isSite(shortcut)
                      ? Language
                      : isFeed(shortcut)
                        ? RssFeed
                        : isTopic(shortcut)
                          ? FeedIcon
                          : isEntry(shortcut)
                            ? Newspaper
                            : FolderOutlined
              }
              loading={
                isFeed(shortcut)
                  ? loadingFeedIds.has(shortcut.id)
                  : loadingFeedIds.size > 0
              }
              selected={
                shortcut.__kind === "history"
                  ? JSON.stringify(shortcut.historyPeriod) ===
                    JSON.stringify(historyPeriod)
                  : shortcut.__kind === "tag"
                    ? tagIds?.length === 1 && tagIds[0] === shortcut.id
                    : isSite(shortcut)
                      ? siteHostname === shortcut.id
                      : isFeed(shortcut)
                        ? feedId === shortcut.id
                        : isTopic(shortcut)
                          ? topicId === shortcut.id
                          : isEntry(shortcut) && articleScopeId === shortcut.id
              }
              onSelectCollection={selectShortcutTarget}
              renderSecondaryAction={
                isEntry(shortcut) ? undefined : () => count
              }
            />
          ) : node.reference.type !== "group" ? (
            <MissingShortcut target={node.reference} />
          ) : null;
        }}
      />
    </ExpandableList>
  );
}
