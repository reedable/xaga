import { pinKey, type PinNode, type PinNodeRef, type PinTarget } from "../pins";
import { historyPeriodId, type HistoryCollection } from "../readingHistory";
import type { Collection, Countable, Entry } from "../types";
import type { SidebarSortMode } from "../hooks/useSidebarSort";
import sortSidebarCollections from "./sortSidebarCollections";

export type SmartFolderShortcut = Countable & {
  __kind: "smart-folder";
  id: string;
  title: string;
  /** A saved Topic or Tag no longer resolves. */
  unavailable: boolean;
};
/** A pinned Tag; it shows no unread count and contributes zero to totals. */
export type TagShortcut = Countable & {
  __kind: "tag";
  id: string;
  title: string;
};
export type ShortcutTarget =
  | Collection
  | (Entry & Countable)
  | SmartFolderShortcut
  | TagShortcut
  | HistoryCollection;
export type ShortcutNode = {
  reference: PinNodeRef;
  title: string;
  unreadCount: number;
  target?: ShortcutTarget;
  children?: ShortcutNode[];
  pending?: boolean;
};
export function shortcutReference(target: ShortcutTarget): PinTarget {
  if ("historyPeriod" in target)
    return { type: "history", id: historyPeriodId(target.historyPeriod) };
  return target.__kind === "site"
    ? { type: "site", hostname: target.id }
    : { type: target.__kind, id: target.id };
}

/** One projection supplies hierarchy, recursive counts and sorting to all views. */
export function projectPinTree(
  nodes: PinNode[],
  targets: ShortcutTarget[],
  mode: SidebarSortMode,
  pending: (target: PinTarget) => boolean,
  visible: (target: PinTarget) => boolean = () => true
): ShortcutNode[] {
  const resolved = new Map(
    targets.map((target) => [pinKey(shortcutReference(target)), target])
  );
  function visit(nodes: PinNode[]): ShortcutNode[] {
    return sortSidebarCollections(
      nodes
        .filter((node) => node.type === "group" || visible(node))
        .map((node): ShortcutNode => {
          if (node.type === "group") {
            const children = visit(node.children);
            return {
              reference: { type: "group", id: node.id },
              title: node.title,
              unreadCount: children.reduce(
                (sum, child) => sum + child.unreadCount,
                0
              ),
              children,
            };
          }
          const target = resolved.get(pinKey(node));
          return {
            reference: node,
            target,
            title:
              target?.title ??
              (pending(node) ? "Loading shortcut…" : "Shortcut unavailable"),
            unreadCount:
              target && !("__kind" in target && target.__kind === "entry")
                ? target.unreadCount
                : 0,
            pending: !target && pending(node),
          };
        }),
      mode
    );
  }
  return visit(nodes);
}

function filterPinTreeByName(
  nodes: ShortcutNode[],
  text: string
): ShortcutNode[] {
  if (!text) return nodes;
  return nodes.flatMap((node) => {
    if (
      node.title.toLocaleLowerCase().includes(text) ||
      (!node.target &&
        !node.children &&
        pinKey(node.reference).toLocaleLowerCase().includes(text))
    )
      return [node];
    const children = node.children && filterPinTreeByName(node.children, text);
    return children?.length ? [{ ...node, children }] : [];
  });
}

/** Keeps the shortcuts that pass `keep`, and the groups that still have one. */
function filterShortcuts(
  nodes: ShortcutNode[],
  keep: (node: ShortcutNode) => boolean
): ShortcutNode[] {
  return nodes.flatMap((node) => {
    if (node.children) {
      const children = filterShortcuts(node.children, keep);
      return children.length ? [{ ...node, children }] : [];
    }
    return node.reference.type === "entry" || keep(node) ? [node] : [];
  });
}

/**
 * Passing `unread` or `saved` turns that filter on. Each set holds the `pinKey`
 * values of the shortcuts without a count for it whose list has rows under it:
 * Tags and History periods for Unread, and History periods for Saved.
 */
export function filterPinTree(
  nodes: ShortcutNode[],
  filter: string,
  {
    unread,
    saved,
  }: { unread?: ReadonlySet<string>; saved?: ReadonlySet<string> } = {}
): ShortcutNode[] {
  let matching = filterPinTreeByName(nodes, filter.trim().toLocaleLowerCase());
  if (unread)
    matching = filterShortcuts(matching, ({ reference, unreadCount }) =>
      reference.type === "tag" || reference.type === "history"
        ? unread.has(pinKey(reference))
        : unreadCount > 0
    );
  if (saved)
    matching = filterShortcuts(matching, ({ reference, target }) =>
      reference.type === "history"
        ? saved.has(pinKey(reference))
        : !!target && target.savedCount > 0
    );
  return matching;
}
