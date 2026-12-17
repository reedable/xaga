import { describe, expect, it } from "vitest";
import { findCounts, matchesCount, sortCollections } from "./collectionCounts";

const collections = [
  { title: "Week 10", unreadCount: 2, savedCount: 0 },
  { title: "week 2", unreadCount: 2, savedCount: 1 },
  { title: "Bravo", unreadCount: 0, savedCount: 3 },
];
const titles = (kind: "unread" | "saved" | null) =>
  sortCollections(collections, kind).map(({ title }) => title);

describe("sortCollections", () => {
  it("puts the highest count first and breaks ties by name", () => {
    expect(titles("unread")).toEqual(["week 2", "Week 10", "Bravo"]);
    expect(titles("saved")).toEqual(["Bravo", "week 2", "Week 10"]);
  });

  it("sorts by name without a count, ignoring case and comparing numbers by value", () => {
    expect(titles(null)).toEqual(["Bravo", "week 2", "Week 10"]);
  });

  it("does not change the order it was given", () => {
    sortCollections(collections, null);
    expect(collections[0].title).toBe("Week 10");
  });
});

it("hides only a Collection whose count is known to be zero", () => {
  expect(matchesCount(collections[0], "unread")).toBe(true);
  expect(matchesCount(collections[0], "saved")).toBe(false);
  expect(matchesCount(collections[0], null)).toBe(true);
  expect(matchesCount(findCounts(undefined, "tag"), "saved")).toBe(true);
  expect(matchesCount(findCounts(new Map(), "tag"), "saved")).toBe(false);
});
