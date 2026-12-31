import {
  favoriteKey,
  type FavoriteNode,
  type FavoriteNodeRef,
  type FavoriteTarget,
} from "../favorites";
import {
  historyPeriodId,
  matchesHistoryCount,
  type HistoryCollection,
} from "../readingHistory";
import type { Collection, Countable, Entry, Folder } from "../types";
import type { CountKind } from "../collectionFilter";
import {
  matchesCount,
  nameMatches,
  normalizeNameText,
  sortCollections,
  type Counted,
  type HeldPlace,
} from "./collectionCounts";

/** The Collection or article that a favorite refers to. */
export type ResolvedFavorite = { held?: HeldPlace } & (
  | (Collection &
      Countable & {
        readonly __kind: "feed" | "topic" | "site" | "tag" | "smart-folder";
        matchCount?: number;
        /** A Smart Folder whose saved Topic or Tag no longer resolves. */
        unavailable?: boolean;
      })
  | HistoryCollection
  | (Entry & Countable)
);
/** A favorite or a folder. An article's own row has no counts. */
export type ResolvedFavoriteNode = Counted & {
  reference: FavoriteNodeRef;
  title: string;
  target?: ResolvedFavorite;
  children?: ResolvedFavoriteNode[];
  pending?: boolean;
};
export function favoriteReference(target: ResolvedFavorite): FavoriteTarget {
  if ("historyPeriod" in target)
    return { type: "history", id: historyPeriodId(target.historyPeriod) };
  return target.__kind === "site"
    ? { type: "site", hostname: target.id }
    : { type: target.__kind, id: target.id };
}

/** The Collection that a folder's row opens, or undefined for another row. */
export function favoriteFolder(
  node: ResolvedFavoriteNode | undefined
): (Folder & Counted) | undefined {
  if (node?.reference.type !== "group") return undefined;
  const { reference, title, entryCount = 0, unreadCount, savedCount } = node;
  const { countPending, matchCount } = node;
  return {
    __kind: "folder",
    id: reference.id,
    title,
    entryCount,
    unreadCount,
    savedCount,
    countPending,
    matchCount,
  };
}

const uncounted = (): Counted => ({
  unreadCount: 0,
  savedCount: 0,
  countPending: true,
});

/** One projection supplies hierarchy, counts and sorting to all views. */
export function projectFavoriteTree(
  nodes: FavoriteNode[],
  targets: ResolvedFavorite[],
  countKind: CountKind | null,
  pending: (target: FavoriteTarget) => boolean,
  visible: (target: FavoriteTarget) => boolean = () => true,
  /** Keeps the folders within a parent in place. */
  holdFolders: (
    folders: ResolvedFavoriteNode[],
    parent: string
  ) => ResolvedFavoriteNode[] = (folders) => folders,
  /** A folder's own counts. The sum of its children's would repeat shared items. */
  countFolder: (id: string) => Counted = uncounted
): ResolvedFavoriteNode[] {
  const resolved = new Map(
    targets.map((target) => [favoriteKey(favoriteReference(target)), target])
  );
  function visit(nodes: FavoriteNode[], parent = ""): ResolvedFavoriteNode[] {
    const resolvedNodes = nodes
      .filter((node) => node.type === "group" || visible(node))
      .map((node): ResolvedFavoriteNode => {
        if (node.type === "group") {
          return {
            reference: { type: "group", id: node.id },
            title: node.title,
            ...countFolder(node.id),
            children: visit(node.children, node.id),
          };
        }
        const target = resolved.get(favoriteKey(node));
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
            counted && "matchCount" in counted ? counted.matchCount : undefined,
          countPending:
            counted && "countPending" in counted
              ? counted.countPending
              : undefined,
          held: counted?.held,
          pending: !target && pending(node),
        };
      });
    // Folders follow, so an expanded one cannot push its siblings out of view.
    return [
      ...sortCollections(
        resolvedNodes.filter((node) => !node.children),
        countKind
      ),
      ...sortCollections(
        holdFolders(
          resolvedNodes.filter((node) => node.children),
          parent
        ),
        countKind
      ),
    ];
  }
  return visit(nodes);
}

/**
 * Keeps the favorites that match the count or whose names contain `text`, and
 * the groups that still have one. A group whose name matches stays whole.
 */
function filterFavoriteTreeByCountOrName(
  nodes: ResolvedFavoriteNode[],
  countKind: CountKind | null,
  text: string,
  matches: typeof matchesCount
): ResolvedFavoriteNode[] {
  return nodes.flatMap((node) => {
    if (nameMatches(node.title, text)) return [node];
    if (node.children) {
      const children = filterFavoriteTreeByCountOrName(
        node.children,
        countKind,
        text,
        matches
      );
      return children.length ? [{ ...node, children }] : [];
    }
    const counted =
      !!countKind &&
      (node.reference.type === "entry" ||
        (node.reference.type === "history"
          ? matchesHistoryCount(node, countKind, matches)
          : matches(node, countKind)));
    return counted ||
      (!node.target && nameMatches(favoriteKey(node.reference), text))
      ? [node]
      : [];
  });
}

/** The number of favorites at every depth. Folders are not counted. */
export function countFavorites(nodes: ResolvedFavoriteNode[]): number {
  return nodes.reduce(
    (total, node) =>
      total + (node.children ? countFavorites(node.children) : 1),
    0
  );
}

/**
 * Applies the Unread, Saved, or library filter count that `countKind` names,
 * and keeps what `text` names, whatever the count. Without a count kind, only
 * the names decide.
 */
export function filterFavoriteTree(
  nodes: ResolvedFavoriteNode[],
  text: string,
  countKind: CountKind | null = null,
  matches = matchesCount
): ResolvedFavoriteNode[] {
  const normalized = normalizeNameText(text);
  return countKind || normalized
    ? filterFavoriteTreeByCountOrName(nodes, countKind, normalized, matches)
    : nodes;
}
