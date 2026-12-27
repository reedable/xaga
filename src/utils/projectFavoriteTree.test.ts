import { expect, it } from "vitest";
import {
  filterFavoriteTree,
  projectFavoriteTree,
  type ResolvedFavoriteNode,
  type ResolvedFavorite,
} from "./projectFavoriteTree";
import { favoriteKey, type FavoriteNode } from "../favorites";
import { historyCollection } from "../readingHistory";

const targets = [
  {
    __kind: "feed",
    id: "f",
    title: "Feed",
    createdAt: "2026-01-01",
    members: [],
    unreadCount: 4,
  },
  {
    __kind: "topic",
    id: "t",
    title: "Topic",
    createdAt: "2026-01-01",
    members: [],
    unreadCount: 4,
  },
  {
    __kind: "entry",
    id: "a",
    title: "Article",
    createdAt: "2026-01-01",
    url: "https://example.com/a",
    unreadCount: 100,
  },
] as ResolvedFavorite[];
const favorites: FavoriteNode[] = [
  {
    type: "group",
    id: "g",
    title: "Research",
    children: [
      { type: "entry", id: "a" },
      {
        type: "group",
        id: "nested",
        title: "Background",
        children: [
          { type: "feed", id: "f" },
          { type: "topic", id: "t" },
        ],
      },
    ],
  },
  { type: "group", id: "empty", title: "Empty", children: [] },
  { type: "topic", id: "missing" },
];
it("sorts each container by recursive counts, counting collections separately and articles as zero", () => {
  const result = projectFavoriteTree(favorites, targets, "unread", () => false);
  expect(result.map((node) => [node.title, node.unreadCount])).toEqual([
    ["Favorite Unavailable", 0],
    ["Research", 8],
    ["Empty", 0],
  ]);
  expect(
    result[1].children?.map((node) => [node.title, node.unreadCount])
  ).toEqual([
    ["Article", 0],
    ["Background", 8],
  ]);
  expect(result[1].children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
    "Topic",
  ]);
  expect(favorites[0].type === "group" && favorites[0].children[0].type).toBe(
    "entry"
  );
});
it("retains ancestor paths, reveals matching group subtrees, and leaves the full projection unchanged", () => {
  const tree = projectFavoriteTree(favorites, targets, null, () => false);
  const filtered = filterFavoriteTree(tree, "  feed ");
  expect(filtered.map((node) => node.title)).toEqual(["Research"]);
  expect(filtered[0].children?.map((node) => node.title)).toEqual([
    "Background",
  ]);
  expect(filtered[0].children?.[0].children?.map((node) => node.title)).toEqual(
    ["Feed"]
  );
  expect(filterFavoriteTree(tree, "research")[0].children).toBe(
    tree.find((node) => node.title === "Research")?.children
  );
  expect(tree.find((node) => node.title === "Research")?.children).toHaveLength(
    2
  );
});
it("preserves unavailable references and loading state within their group", () => {
  const tree = projectFavoriteTree(
    [
      {
        type: "group",
        id: "g",
        title: "Group",
        children: [{ type: "topic", id: "missing" }],
      },
    ],
    [],
    "unread",
    () => true
  );
  expect(tree[0].children?.[0]).toMatchObject({
    pending: true,
    title: "Loading Favorite…",
    reference: { type: "topic", id: "missing" },
  });
});

it("keeps article favorites, favorites with unread items, and whatever the text names, whatever its count", () => {
  const tree = projectFavoriteTree(
    favorites,
    targets.map((target) =>
      target.__kind === "topic" ? { ...target, unreadCount: 0 } : target
    ),
    null,
    () => false
  );

  // A group whose name matches stays whole.
  const [research] = filterFavoriteTree(tree, "research", "unread");
  expect(research.children?.map((node) => node.title)).toEqual([
    "Article",
    "Background",
  ]);
  expect(research.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
    "Topic",
  ]);
  // Without unread items, the Topic stays because its name matches.
  const topicOnly = filterFavoriteTree(tree, "topic", "unread").find(
    (node) => node.title === "Research"
  );
  expect(topicOnly?.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
    "Topic",
  ]);
  // The count alone keeps the Feed, and drops the Topic and the empty group.
  const [counted] = filterFavoriteTree(tree, "", "unread");
  expect(counted.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
  ]);
  expect(
    filterFavoriteTree(tree, "", "unread").map((node) => node.title)
  ).toEqual(["Research"]);
  expect(filterFavoriteTree(tree, "article", "unread")[0].unreadCount).toBe(
    research.unreadCount
  );
});

it("keeps favorites with Saved items, the groups that hold them, and article favorites", () => {
  const counts = { entryCount: 0, unreadCount: 0 };
  const historyCounts = new Map([
    ["today", { entryCount: 3, unreadCount: 2, savedCount: 0 }],
    ["yearToDate", { entryCount: 4, unreadCount: 2, savedCount: 1 }],
  ]);
  const tree = projectFavoriteTree(
    [
      {
        type: "group",
        id: "g",
        title: "Mixed",
        children: [
          { type: "feed", id: "f" },
          { type: "topic", id: "t" },
          { type: "entry", id: "a" },
        ],
      },
      {
        type: "group",
        id: "none",
        title: "None saved",
        children: [{ type: "tag", id: "unused" }],
      },
      { type: "tag", id: "used" },
      { type: "smart-folder", id: "folder" },
      { type: "history", id: "today" },
      { type: "history", id: "yearToDate" },
      { type: "history", id: "lastSevenDays" },
      { type: "topic", id: "missing" },
    ],
    [
      { ...targets[0], savedCount: 0 },
      { ...targets[1], unreadCount: 0, savedCount: 1 },
      { ...targets[2], savedCount: 0 },
      {
        __kind: "tag",
        id: "unused",
        title: "Unused",
        ...counts,
        savedCount: 0,
      },
      { __kind: "tag", id: "used", title: "Used", ...counts, savedCount: 3 },
      {
        __kind: "smart-folder",
        id: "folder",
        title: "Folder",
        unavailable: false,
        ...counts,
        savedCount: 2,
      },
      historyCollection({ type: "today" }, historyCounts),
      historyCollection({ type: "yearToDate" }, historyCounts),
      // A period that has not been counted yet stays visible.
      historyCollection({ type: "lastSevenDays" }, historyCounts),
    ] as ResolvedFavorite[],
    null,
    () => false
  );
  const keys = (nodes: ResolvedFavoriteNode[]): string[] =>
    nodes.flatMap((node) =>
      node.children ? keys(node.children) : [favoriteKey(node.reference)]
    );

  const filtered = filterFavoriteTree(tree, "", "saved");
  expect(keys(filtered).sort()).toEqual([
    "entry:a",
    "history:lastSevenDays",
    "history:yearToDate",
    "smart-folder:folder",
    "tag:used",
    "topic:t",
  ]);
  expect(filtered.map((node) => node.title)).not.toContain("None saved");
  expect(tree.find((node) => node.title === "Mixed")).toMatchObject({
    unreadCount: 4,
    savedCount: 1,
  });

  // Unread keeps a History period with no unread articles, but no other favorite.
  const none = new Map([
    ["today", { entryCount: 3, unreadCount: 0, savedCount: 0 }],
  ]);
  const unread = projectFavoriteTree(
    [
      { type: "history", id: "today" },
      { type: "tag", id: "unused" },
    ],
    [
      historyCollection({ type: "today" }, none),
      { __kind: "tag", id: "unused", title: "Unused", ...counts },
    ] as ResolvedFavorite[],
    null,
    () => false
  );
  expect(keys(filterFavoriteTree(unread, "", "unread"))).toEqual([
    "history:today",
  ]);
});

it("lists folders after favorites at every level, whatever their totals", () => {
  const titles = (nodes: ResolvedFavoriteNode[]): unknown[] =>
    nodes.map((node) =>
      node.children ? [node.title, titles(node.children)] : node.title
    );
  // The folder holds more unread items than the Topic beside it.
  const tree: FavoriteNode[] = [
    {
      type: "group",
      id: "outer",
      title: "Alpha",
      children: [
        {
          type: "group",
          id: "inner",
          title: "Beta",
          children: [
            { type: "feed", id: "f" },
            { type: "entry", id: "a" },
          ],
        },
        { type: "topic", id: "t" },
      ],
    },
    { type: "topic", id: "missing" },
  ];
  for (const countKind of ["unread", null] as const)
    expect(
      titles(projectFavoriteTree(tree, targets, countKind, () => false))
    ).toEqual([
      "Favorite Unavailable",
      ["Alpha", ["Topic", ["Beta", expect.any(Array)]]],
    ]);
});

it("names a favorite Feed or article by its displayed title, and a Topic as saved", () => {
  const title = "&lt;canvas&gt;\u202E<script>steal()</script>";
  const tree = projectFavoriteTree(
    [
      { type: "feed", id: "f" },
      { type: "entry", id: "a" },
      { type: "topic", id: "t" },
    ],
    targets.map((target) => ({ ...target, title })) as ResolvedFavorite[],
    null,
    () => false
  );
  expect(
    Object.fromEntries(tree.map((node) => [node.reference.type, node.title]))
  ).toEqual({ feed: "<canvas>", entry: "<canvas>", topic: title });
});
