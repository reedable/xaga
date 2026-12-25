import { expect, it } from "vitest";
import { listFavoriteDestinations, type FavoriteNode } from "./favorites";

const group = (
  id: string,
  title: string,
  children: FavoriteNode[] = []
): FavoriteNode => ({ type: "group", id, title, children });

it("lists destinations by name within each parent, keeping children under it", () => {
  const tree: FavoriteNode[] = [
    group("a", "Aaa"),
    { type: "feed", id: "feed" },
    group("z", "Zzzz", [group("w10", "Week 10"), group("w2", "week 2")]),
    group("c", "Ccccc"),
  ];
  expect(listFavoriteDestinations(tree).map(({ title }) => title)).toEqual([
    "Aaa",
    "Ccccc",
    "Zzzz",
    "Zzzz / week 2",
    "Zzzz / Week 10",
  ]);
  // The stored order is not rewritten.
  expect(tree.map((node) => node.type === "group" && node.title)).toEqual([
    "Aaa",
    false,
    "Zzzz",
    "Ccccc",
  ]);
});
