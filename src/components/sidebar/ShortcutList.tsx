import ShortcutTree from "./ShortcutTree";
import {
  countShortcuts,
  filterPinTree,
  projectPinTree,
  shortcutReference,
  type ShortcutNode,
  type ShortcutTarget,
} from "../../utils/projectPinTree";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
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
import { shortcutIcon } from "../collectionIcons";
import ExpandableList from "./ExpandableList";
import type { AddAction } from "./SidebarAddControl";
import css from "./ShortcutList.module.css";
import SidebarEntity from "./SidebarEntity";

import type { PinTarget } from "../../pins";
import MissingShortcut from "./MissingShortcut";

type ShortcutListProps = {
  missing?: PinTarget[];
  hierarchy?: ShortcutNode[];
  filter?: string;
  isExpanded?: boolean;
  /** Each new number asks for a new folder. */
  createRequest?: number;
  shortcuts: ShortcutTarget[];
  onClickHeader: () => void;
  /** What the context menu of the section header offers. */
  addActions?: AddAction[];
  onEditFeed?: (feed: Feed) => void;
  onEditTopic?: (topic: Topic) => void;
  onEditSite?: (site: Site) => void;
};

export default function ShortcutList({
  missing = [],
  hierarchy,
  filter = "",
  isExpanded = false,
  createRequest = 0,
  shortcuts,
  onClickHeader,
  addActions,
  onEditFeed,
  onEditTopic,
  onEditSite,
}: ShortcutListProps) {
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
        onEditSite && { label: "Site Settings…", run: () => onEditSite(target) }
      );
    if (isFeed(target))
      return (
        onEditFeed && { label: "Edit Feed…", run: () => onEditFeed(target) }
      );
    if (isTopic(target))
      return (
        onEditTopic && { label: "Edit Topic…", run: () => onEditTopic(target) }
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
      label="Favorites"
      isExpanded={isExpanded}
      onClickHeader={onClickHeader}
      addActions={addActions}
    >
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
                icon={shortcutIcon(shortcut)}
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
              icon={shortcutIcon(shortcut)}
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
