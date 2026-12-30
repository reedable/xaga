import { expect, it } from "vitest";
import { matchesCount, sortCollections } from "./collectionCounts";
import { holdPlaces, type HeldOrder } from "./heldOrder";

type Collection = {
  id: string;
  title: string;
  unreadCount: number;
  savedCount: number;
};

function listed(order: HeldOrder, collections: Collection[]) {
  const held = holdPlaces(
    order,
    "feeds",
    collections,
    ({ id }) => id,
    "unread"
  );
  return sortCollections(
    held.filter((collection) => matchesCount(collection, "unread")),
    "unread"
  ).map(({ title, unreadCount }) => `${title} ${unreadCount}`);
}
const collection = (title: string, unreadCount: number, id = title) => ({
  id,
  title,
  unreadCount,
  savedCount: 0,
});
const settled = (): HeldOrder => ({ settlesAt: 0, sections: new Map() });

it("keeps every row in place when counts change, and orders again for a new filter", () => {
  const order = settled();
  listed(order, [collection("A", 3), collection("B", 2), collection("C", 0)]);
  const changed = [collection("A", 0), collection("B", 5), collection("C", 4)];
  expect(listed(order, changed)).toEqual(["A 0", "B 5"]);
  expect(listed(settled(), changed)).toEqual(["B 5", "C 4"]);
});

it("keeps a renamed row in place, drops a deleted one, and adds a new one once it has items", () => {
  const order = settled();
  listed(order, [collection("A", 2), collection("B", 2), collection("C", 1)]);
  const renamed = collection("Z", 2, "A");
  expect(
    listed(order, [renamed, collection("C", 1), collection("New", 0)])
  ).toEqual(["Z 2", "C 1"]);
  expect(
    listed(order, [renamed, collection("C", 1), collection("New", 3)])
  ).toEqual(["New 3", "Z 2", "C 1"]);
});

it("follows the counts until the order settles", () => {
  const order: HeldOrder = { settlesAt: Infinity, sections: new Map() };
  listed(order, [collection("A", 2), collection("B", 1)]);
  const read = [collection("A", 0), collection("B", 1)];
  expect(listed(order, read)).toEqual(["B 1"]);
  order.settlesAt = 0;
  expect(listed(order, [collection("A", 2), collection("B", 0)])).toEqual([
    "B 0",
  ]);
});
