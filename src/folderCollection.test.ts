import { expect, it } from "vitest";
import {
  isCollection,
  isManagedCollection,
  isManagedEntity,
  isSite,
  isTag,
} from "./domain";

const folder = {
  __kind: "folder",
  id: "research",
  title: "Research",
  entryCount: 3,
  unreadCount: 2,
  savedCount: 1,
};

it("recognizes a folder in Favorites as a Collection", () => {
  expect(isCollection(folder)).toBe(true);
});

it("does not take a folder for another kind of Collection", () => {
  expect(isManagedEntity(folder)).toBe(false);
  expect(isManagedCollection(folder)).toBe(false);
  expect(isSite(folder)).toBe(false);
  expect(isTag(folder)).toBe(false);
});
