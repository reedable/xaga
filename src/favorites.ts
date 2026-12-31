import sortByTitle from "./utils/sortByTitle";

export type FavoriteTarget =
  | {
      type: "entry" | "feed" | "topic" | "smart-folder" | "history" | "tag";
      id: string;
    }
  | { type: "site"; hostname: string };
export type FavoriteGroup = {
  type: "group";
  id: string;
  title: string;
  children: FavoriteNode[];
};
export type FavoriteNode = FavoriteTarget | FavoriteGroup;
export type FavoriteNodeRef = FavoriteTarget | { type: "group"; id: string };
export type FavoritePlacement = {
  parent: string | null;
  moveExisting: boolean;
};
export type FavoriteEdit =
  | { action: "createGroup"; id: string; title: string; parent: string | null }
  | { action: "renameGroup"; id: string; title: string }
  | { action: "deleteGroup"; id: string }
  | { action: "move"; node: FavoriteNodeRef; parent: string | null };
export type FavoriteChange =
  | { target: FavoriteTarget; favorited: boolean }
  | { edit: FavoriteEdit };
export function favoriteTargets(nodes: FavoriteNode[]): FavoriteTarget[] {
  return nodes.flatMap((node) =>
    node.type === "group" ? favoriteTargets(node.children) : [node]
  );
}
/** Every folder at every depth. */
export function favoriteFolders(nodes: FavoriteNode[]): FavoriteGroup[] {
  return nodes.flatMap((node) =>
    node.type === "group" ? [node, ...favoriteFolders(node.children)] : []
  );
}
export type FavoriteMenuItem = {
  key: string;
  title: string;
  enabled: boolean;
  children?: FavoriteMenuItem[];
};
export function favoriteKey(target: FavoriteNodeRef): string {
  return `${target.type}:${target.type === "site" ? target.hostname : target.id}`;
}

/** Every group by its path, in name order within each parent. */
export function listFavoriteDestinations(
  nodes: FavoriteNode[],
  excludedGroup?: string
): { id: string; title: string }[] {
  const visit = (
    children: FavoriteNode[],
    path: string[]
  ): { id: string; title: string }[] =>
    children
      .filter((node) => node.type === "group")
      .sort(sortByTitle)
      .flatMap((node) => {
        if (node.id === excludedGroup) return [];
        const segments = [...path, node.title];
        return [
          {
            id: node.id,
            title: segments
              .map((segment) =>
                /[/"\\]/.test(segment) ? JSON.stringify(segment) : segment
              )
              .join(" / "),
          },
          ...visit(node.children, segments),
        ];
      });
  const groups = visit(nodes, []);
  const counts = new Map<string, number>();
  for (const { title } of groups)
    counts.set(title, (counts.get(title) ?? 0) + 1);
  // Reserve unique path labels so the disambiguator cannot collide with a title.
  const reserved = new Set([
    "No Favorite",
    "Top Level",
    "Top Level of Favorites",
    "Folder Unavailable",
  ]);
  const used = new Set([...counts.keys(), ...reserved]);
  return groups.map(({ id, title }) => {
    if (counts.get(title) === 1 && !reserved.has(title)) return { id, title };
    let label = `${title} (${id})`;
    while (used.has(label)) label = `${label} (${id})`;
    used.add(label);
    return { id, title: label };
  });
}
