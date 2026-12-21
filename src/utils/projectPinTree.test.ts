import { expect, it } from "vitest";
import {
  filterPinTree,
  projectPinTree,
  type ShortcutNode,
  type ShortcutTarget,
} from "./projectPinTree";
import { pinKey, type PinNode } from "../pins";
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
] as ShortcutTarget[];
const pins: PinNode[] = [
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
  const result = projectPinTree(pins, targets, "unread", () => false);
  expect(result.map((node) => [node.title, node.unreadCount])).toEqual([
    ["Favorite unavailable", 0],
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
  expect(pins[0].type === "group" && pins[0].children[0].type).toBe("entry");
});
it("retains ancestor paths, reveals matching group subtrees, and leaves the full projection unchanged", () => {
  const tree = projectPinTree(pins, targets, null, () => false);
  const filtered = filterPinTree(tree, "  feed ");
  expect(filtered.map((node) => node.title)).toEqual(["Research"]);
  expect(filtered[0].children?.map((node) => node.title)).toEqual([
    "Background",
  ]);
  expect(filtered[0].children?.[0].children?.map((node) => node.title)).toEqual(
    ["Feed"]
  );
  expect(filterPinTree(tree, "research")[0].children).toBe(
    tree.find((node) => node.title === "Research")?.children
  );
  expect(tree.find((node) => node.title === "Research")?.children).toHaveLength(
    2
  );
});
it("preserves unavailable references and loading state within their group", () => {
  const tree = projectPinTree(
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
    title: "Loading favorite…",
    reference: { type: "topic", id: "missing" },
  });
});

it("keeps article shortcuts, shortcuts with unread items, and whatever the text names, whatever its count", () => {
  const tree = projectPinTree(
    pins,
    targets.map((target) =>
      target.__kind === "topic" ? { ...target, unreadCount: 0 } : target
    ),
    null,
    () => false
  );

  // A group whose name matches stays whole.
  const [research] = filterPinTree(tree, "research", "unread");
  expect(research.children?.map((node) => node.title)).toEqual([
    "Article",
    "Background",
  ]);
  expect(research.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
    "Topic",
  ]);
  // Without unread items, the Topic stays because its name matches.
  const topicOnly = filterPinTree(tree, "topic", "unread").find(
    (node) => node.title === "Research"
  );
  expect(topicOnly?.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
    "Topic",
  ]);
  // The count alone keeps the Feed, and drops the Topic and the empty group.
  const [counted] = filterPinTree(tree, "", "unread");
  expect(counted.children?.[1].children?.map((node) => node.title)).toEqual([
    "Feed",
  ]);
  expect(filterPinTree(tree, "", "unread").map((node) => node.title)).toEqual([
    "Research",
  ]);
  expect(filterPinTree(tree, "article", "unread")[0].unreadCount).toBe(
    research.unreadCount
  );
});

it("keeps shortcuts with Saved items, the groups that hold them, and article shortcuts", () => {
  const counts = { entryCount: 0, unreadCount: 0 };
  const historyCounts = new Map([
    ["today", { entryCount: 3, unreadCount: 2, savedCount: 0 }],
    ["yearToDate", { entryCount: 4, unreadCount: 2, savedCount: 1 }],
  ]);
  const tree = projectPinTree(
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
    ] as ShortcutTarget[],
    null,
    () => false
  );
  const keys = (nodes: ShortcutNode[]): string[] =>
    nodes.flatMap((node) =>
      node.children ? keys(node.children) : [pinKey(node.reference)]
    );

  const filtered = filterPinTree(tree, "", "saved");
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
});

it("lists folders after shortcuts at every level, whatever their totals", () => {
  const titles = (nodes: ShortcutNode[]): unknown[] =>
    nodes.map((node) =>
      node.children ? [node.title, titles(node.children)] : node.title
    );
  // The folder holds more unread items than the Topic beside it.
  const tree: PinNode[] = [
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
      titles(projectPinTree(tree, targets, countKind, () => false))
    ).toEqual([
      "Favorite unavailable",
      ["Alpha", ["Topic", ["Beta", expect.any(Array)]]],
    ]);
});
