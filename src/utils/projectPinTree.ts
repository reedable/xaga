import { pinKey, type PinNode, type PinNodeRef, type PinTarget } from "../pins";
import { historyPeriodId, type HistoryCollection } from "../readingHistory";
import type { Collection, Countable, Entry } from "../types";
import type { CountKind } from "../collectionFilter";
import {
  matchesCount,
  sortCollections,
  type Counted,
} from "./collectionCounts";

export type SmartFolderShortcut = Countable &
  Counted & {
    __kind: "smart-folder";
    id: string;
    title: string;
    /** A saved Topic or Tag no longer resolves. */
    unavailable: boolean;
  };
export type TagShortcut = Countable &
  Counted & {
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
/** A group's counts are the sums of its children's. Articles contribute zero. */
export type ShortcutNode = Counted & {
  reference: PinNodeRef;
  title: string;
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

function sum(nodes: ShortcutNode[], count: "unreadCount" | "savedCount") {
  return nodes.reduce((total, node) => total + node[count], 0);
}

/** Undefined until a descendant has a number of matches. */
function sumMatches(nodes: ShortcutNode[]) {
  const counted = nodes.filter((node) => node.matchCount !== undefined);
  return counted.length
    ? counted.reduce((total, node) => total + node.matchCount!, 0)
    : undefined;
}

/** One projection supplies hierarchy, recursive counts and sorting to all views. */
export function projectPinTree(
  nodes: PinNode[],
  targets: ShortcutTarget[],
  countKind: CountKind | null,
  pending: (target: PinTarget) => boolean,
  visible: (target: PinTarget) => boolean = () => true
): ShortcutNode[] {
  const resolved = new Map(
    targets.map((target) => [pinKey(shortcutReference(target)), target])
  );
  function visit(nodes: PinNode[]): ShortcutNode[] {
    const sorted = sortCollections(
      nodes
        .filter((node) => node.type === "group" || visible(node))
        .map((node): ShortcutNode => {
          if (node.type === "group") {
            const children = visit(node.children);
            return {
              reference: { type: "group", id: node.id },
              title: node.title,
              unreadCount: sum(children, "unreadCount"),
              savedCount: sum(children, "savedCount"),
              matchCount: sumMatches(children),
              children,
            };
          }
          const target = resolved.get(pinKey(node));
          const counted = node.type === "entry" ? undefined : target;
          return {
            reference: node,
            target,
            title:
              target?.title ??
              (pending(node) ? "Loading shortcut…" : "Shortcut unavailable"),
            unreadCount: counted?.unreadCount ?? 0,
            savedCount: counted?.savedCount ?? 0,
            matchCount:
              counted && "matchCount" in counted
                ? counted.matchCount
                : undefined,
            countPending:
              counted && "countPending" in counted
                ? counted.countPending
                : undefined,
            pending: !target && pending(node),
          };
        }),
      countKind
    );
    // Folders follow, so an expanded one cannot push its siblings out of view.
    return [
      ...sorted.filter((node) => !node.children),
      ...sorted.filter((node) => node.children),
    ];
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

/** Keeps the shortcuts that match the count, and the groups that still have one. */
function filterPinTreeByCount(
  nodes: ShortcutNode[],
  countKind: CountKind
): ShortcutNode[] {
  return nodes.flatMap((node) => {
    if (node.children) {
      const children = filterPinTreeByCount(node.children, countKind);
      return children.length ? [{ ...node, children }] : [];
    }
    return node.reference.type === "entry" || matchesCount(node, countKind)
      ? [node]
      : [];
  });
}

/** The number of shortcuts at every depth. Folders are not counted. */
export function countShortcuts(nodes: ShortcutNode[]): number {
  return nodes.reduce(
    (total, node) =>
      total + (node.children ? countShortcuts(node.children) : 1),
    0
  );
}

/** Applies the name filter, and the Unread or Saved filter that `countKind` names. */
export function filterPinTree(
  nodes: ShortcutNode[],
  filter: string,
  countKind: CountKind | null = null
): ShortcutNode[] {
  const matching = filterPinTreeByName(
    nodes,
    filter.trim().toLocaleLowerCase()
  );
  return countKind ? filterPinTreeByCount(matching, countKind) : matching;
}
