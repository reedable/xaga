import { expect, it } from "vitest";
import type { Entry } from "../types";
import { getEntityDate } from "./formatDate";

it("uses the first usable article timestamp in display order", () => {
  const article: Entry = {
    __kind: "entry",
    id: "article",
    title: "Article",
    url: "https://example.org",
    isPinned: false,
    isUnread: true,
    updatedAt: "2026-03-01",
    publishedAt: "2026-02-01",
    createdAt: "2026-01-01",
  };

  expect(getEntityDate(article)).toEqual(new Date("2026-03-01"));
  expect(getEntityDate({ ...article, updatedAt: "invalid" })).toEqual(
    new Date("2026-02-01")
  );
  expect(
    getEntityDate({
      ...article,
      updatedAt: "1970-01-01",
      publishedAt: undefined,
    })
  ).toEqual(new Date("2026-01-01"));
});
