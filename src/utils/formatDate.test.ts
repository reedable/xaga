import { describe, expect, it } from "vitest";
import type { Entry } from "../types";
import { getEntityDate } from "./formatDate";

it("uses the first usable article timestamp in display order", () => {
  const article: Entry = {
    __kind: "entry",
    color: null,
    id: "article",
    title: "Article",
    url: "https://example.org",
    isFavorite: false,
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

it("displays the effective date supplied by Rust for saved entities", () => {
  const article: Entry = {
    __kind: "entry",
    color: null,
    id: "article",
    title: "Article",
    url: "https://example.org",
    isFavorite: false,
    createdAt: "2026-01-01",
    updatedAt: "2026-03-01",
    effectiveAt: "2026-02-01T00:00:00Z",
  };

  expect(getEntityDate(article)).toEqual(new Date("2026-02-01T00:00:00Z"));
  expect(getEntityDate({ ...article, effectiveAt: null })).toBeNull();
});

describe("future-dated Entry timestamps", () => {
  const now = Date.parse("2026-12-21T12:00:00Z");
  const entry = (fields: Partial<Entry>): Entry => ({
    __kind: "entry",
    color: null,
    id: "entry",
    title: "Entry",
    url: "https://example.org",
    isFavorite: false,
    isUnread: true,
    createdAt: "2026-12-20T12:00:00Z",
    ...fields,
  });

  it("prefers an eligible update over publication", () => {
    const value = entry({
      updatedAt: "2026-12-20T18:00:00Z",
      publishedAt: "2026-12-19T00:00:00Z",
    });
    expect(getEntityDate(value, now)).toEqual(new Date("2026-12-20T18:00:00Z"));
  });

  it("falls back from a future update to an eligible publication", () => {
    const value = entry({
      updatedAt: "2026-12-23T00:00:00Z",
      publishedAt: "2026-12-19T00:00:00Z",
    });
    expect(getEntityDate(value, now)).toEqual(new Date("2026-12-19T00:00:00Z"));
  });

  it("falls back from future publisher dates to first seen", () => {
    const value = entry({
      updatedAt: "2026-12-23T00:00:00Z",
      publishedAt: "2026-12-22T00:00:00Z",
    });
    expect(getEntityDate(value, now)).toEqual(new Date("2026-12-20T12:00:00Z"));
  });

  it("accepts a timestamp equal to the evaluation time", () => {
    const value = entry({ updatedAt: "2026-12-21T12:00:00Z" });
    expect(getEntityDate(value, now)).toEqual(new Date(now));
  });

  it("returns no date when every candidate is unavailable or future", () => {
    const value = entry({
      updatedAt: "1970-01-01T00:00:00Z",
      publishedAt: "invalid",
      createdAt: "2026-12-22T00:00:00Z",
    });
    expect(getEntityDate(value, now)).toBeNull();
  });

  it("selects a future timestamp once the evaluation time reaches it", () => {
    const value = entry({
      updatedAt: "2026-12-23T00:00:00Z",
      publishedAt: "2026-12-19T00:00:00Z",
    });
    const reached = Date.parse("2026-12-23T00:00:00Z");
    expect(getEntityDate(value, reached - 1)).toEqual(
      new Date("2026-12-19T00:00:00Z")
    );
    expect(getEntityDate(value, reached)).toEqual(new Date(reached));
  });
});
