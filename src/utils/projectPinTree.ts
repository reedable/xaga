import { pinKey, type PinNode, type PinNodeRef, type PinTarget } from "../pins";
import { historyPeriodId, type HistoryCollection } from "../readingHistory";
import type { Collection, Countable, Entry } from "../types";
import type { CountKind } from "../collectionFilter";
import {
  matchesCount,
  nameMatches,
  normalizeNameText,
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
  | (Collection & Countable)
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

function sum(
  nodes: ShortcutNode[],
  count: "entryCount" | "unreadCount" | "savedCount"
) {
  return nodes.reduce((total, node) => total + (node[count] ?? 0), 0);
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
              entryCount: sum(children, "entryCount"),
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
              (pending(node) ? "Loading Favorite…" : "Favorite Unavailable"),
            entryCount: counted?.entryCount ?? 0,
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

/**
 * Keeps the shortcuts that match the count or whose names contain `text`, and
 * the groups that still have one. A group whose name matches stays whole.
 */
function filterPinTreeByCountOrName(
  nodes: ShortcutNode[],
  countKind: CountKind | null,
  text: string
): ShortcutNode[] {
  return nodes.flatMap((node) => {
    if (nameMatches(node.title, text)) return [node];
    if (node.children) {
      const children = filterPinTreeByCountOrName(
        node.children,
        countKind,
        text
      );
      return children.length ? [{ ...node, children }] : [];
    }
    const counted =
      !!countKind &&
      (node.reference.type === "entry" || matchesCount(node, countKind));
    return counted ||
      (!node.target && nameMatches(pinKey(node.reference), text))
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

/**
 * Applies the Unread, Saved, or library filter count that `countKind` names,
 * and keeps what `text` names, whatever the count. Without a count kind, only
 * the names decide.
 */
export function filterPinTree(
  nodes: ShortcutNode[],
  text: string,
  countKind: CountKind | null = null
): ShortcutNode[] {
  const normalized = normalizeNameText(text);
  return countKind || normalized
    ? filterPinTreeByCountOrName(nodes, countKind, normalized)
    : nodes;
}
