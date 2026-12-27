import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Entry } from "../../types";

const store = new Map<string, unknown>();
vi.mock("../../storage/viewState", () => ({
  getViewState: vi.fn(async (key: string) => store.get(key)),
  setViewState: vi.fn(async (key: string, value: unknown) => {
    store.set(key, value);
  }),
  deleteViewState: vi.fn(async (key: string) => {
    store.delete(key);
  }),
}));

import {
  matchesFilter,
  mergeNewFeedList,
  readNewFeedList,
  removeNewFeedList,
  saveNewFeedList,
} from "./newFeedList";

const article = (id: string, extra: Partial<Entry> = {}): Entry => ({
  __kind: "entry",
  color: null,
  id,
  title: `Article ${id}`,
  url: `https://example.com/${id}`,
  createdAt: "2026-01-01T00:00:00Z",
  isUnread: true,
  isSaved: false,
  isFavorite: false,
  ...extra,
});

describe("new feed list cache", () => {
  beforeEach(() => store.clear());

  it("is kept separately for each library and feed", async () => {
    await saveNewFeedList("/one/library", "feed-a", [article("a")]);
    await saveNewFeedList("/two/library", "feed-a", [article("b")]);
    await saveNewFeedList("/one/library", "feed-b", [article("c")]);

    expect((await readNewFeedList("/one/library", "feed-a"))?.[0].id).toBe("a");
    expect((await readNewFeedList("/two/library", "feed-a"))?.[0].id).toBe("b");
    expect((await readNewFeedList("/one/library", "feed-b"))?.[0].id).toBe("c");
  });

  it("is removed when asked", async () => {
    await saveNewFeedList("/lib/x", "feed-a", [article("a")]);
    await removeNewFeedList("/lib/x", "feed-a");
    expect(await readNewFeedList("/lib/x", "feed-a")).toBeUndefined();
  });

  it("treats a missing or unreadable cache as a miss", async () => {
    expect(await readNewFeedList("/lib/x", "feed-a")).toBeUndefined();
    store.set(JSON.stringify(["new-feed-list-v1", "x", "/lib/x", "feed-a"]), [
      { id: "no kind" },
    ]);
    expect(await readNewFeedList("/lib/x", "feed-a")).toBeUndefined();
  });

  it("uses the index's information for what it has and keeps the rest", () => {
    const saved = [article("a"), article("b"), article("c")];
    const indexed = [
      article("a", { isUnread: false, title: "From the index" }),
      article("c", { color: "blue" }),
    ];

    const { entries, complete } = mergeNewFeedList(indexed, saved);

    expect(complete).toBe(false);
    expect(entries.map(({ id }) => id)).toEqual(["a", "b", "c"]);
    expect(entries[0]).toMatchObject({ title: "From the index" });
    expect(entries[1].title).toBe("Article b");
    expect(entries[2].color).toBe("blue");
  });

  it("is complete once the index has every saved article", () => {
    const saved = [article("a"), article("b")];
    const indexed = [article("b"), article("a"), article("z")];

    const { entries, complete } = mergeNewFeedList(indexed, saved);

    expect(complete).toBe(true);
    expect(entries).toBe(indexed);
  });

  it("applies the filter to saved and indexed articles alike", () => {
    expect(matchesFilter(article("a"), "unread")).toBe(true);
    expect(matchesFilter(article("a", { isUnread: false }), "unread")).toBe(
      false
    );
    expect(matchesFilter(article("a"), "saved")).toBe(false);
    expect(matchesFilter(article("a", { color: "red" }), "saved")).toBe(false);
    expect(matchesFilter(article("a", { isSaved: true }), "saved")).toBe(true);
    expect(
      matchesFilter(
        {
          __kind: "annotation",
          id: "note",
          title: "Note",
          reference: "a",
          createdAt: "",
          url: "",
          color: "",
          isSaved: true,
        },
        "saved"
      )
    ).toBe(true);
    expect(matchesFilter(article("a", { isUnread: false }), "all")).toBe(true);
  });
});
