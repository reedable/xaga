import { beforeEach, expect, it, vi } from "vitest";
import { getViewState, setViewState } from "../../storage/viewState";
import { ALL_ENTITIES, IMPORTED } from "../../collections";
import {
  matchesStartupViewport,
  readStartupView,
  saveStartupView,
  summarizeStartupRow,
} from "./startupViewSnapshot";

vi.mock("../../storage/viewState", () => ({
  getViewState: vi.fn(),
  setViewState: vi.fn(),
}));

const first = "/private/first/Library";
const second = "/private/second/Library";
const snapshot = {
  route: { collectionId: ALL_ENTITIES.id },
  filter: "all" as const,
  rows: [],
};

beforeEach(() => {
  vi.resetAllMocks();
  const storage = new Map<string, unknown>();
  vi.mocked(getViewState).mockImplementation(
    async (key) => storage.get(key) as never
  );
  vi.mocked(setViewState).mockImplementation(async (key, value) => {
    storage.set(key, structuredClone(value));
  });
});

it("replaces a library's last view and keeps same-name libraries independent", async () => {
  await saveStartupView(first, snapshot);
  expect(await readStartupView(second)).toBeUndefined();
  await saveStartupView(second, { ...snapshot, filter: "saved" });
  await saveStartupView(first, { ...snapshot, filter: "unread" });
  expect(await readStartupView(first)).toMatchObject({ filter: "unread" });
  expect(await readStartupView(second)).toMatchObject({ filter: "saved" });
});

it("treats malformed, missing, and unreadable data as a cache miss", async () => {
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(getViewState).mockResolvedValueOnce({
    ...snapshot,
    anchor: "missing",
  });
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(getViewState).mockRejectedValueOnce(new Error("read failed"));
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(setViewState).mockRejectedValueOnce(new Error("write failed"));
  await expect(saveStartupView(first, snapshot)).resolves.toBeUndefined();
});

it("restores a view saved with ListView text and tag filters without them", async () => {
  vi.mocked(getViewState).mockResolvedValueOnce({
    ...snapshot,
    filter: "saved",
    text: "news",
    filterTagIds: ["tag"],
  });
  const restored = await readStartupView(first);
  expect(restored).toMatchObject({ filter: "saved" });
  expect(restored).not.toHaveProperty("text");
  expect(restored).not.toHaveProperty("filterTagIds");
});

it("compares ordered summaries in the anchored viewport", () => {
  const article = (id: string, title: string) => ({
    __kind: "entry" as const,
    id,
    title,
    createdAt: "2026-12-11",
    url: "https://example.org/article",
    isFavorite: false,
  });
  const firstRow = article("first", "News one");
  const secondRow = article("second", "News two");
  const saved = {
    ...snapshot,
    anchor: firstRow.id,
    rows: [firstRow, secondRow].map(summarizeStartupRow),
  };
  const before = article("before", "Before the viewport");
  const outside = article("outside", "News outside viewport");

  expect(matchesStartupViewport(saved, [before, firstRow, secondRow])).toBe(
    true
  );
  expect(matchesStartupViewport(saved, [firstRow, secondRow, outside])).toBe(
    true
  );
  expect(matchesStartupViewport(saved, [firstRow, outside, secondRow])).toBe(
    false
  );
  const readStateChanged = { ...secondRow, isUnread: true };
  expect(matchesStartupViewport(saved, [firstRow, readStateChanged])).toBe(
    false
  );
  expect(matchesStartupViewport(saved, [secondRow])).toBe(false);
});

it("restores Imported with the date of each import", async () => {
  const row = {
    id: "article",
    articleId: "article",
    kind: "entry" as const,
    title: "Article",
    color: null,
    // Rust writes the offset and microseconds.
    importedAt: "2026-12-26T10:00:00.123456+00:00",
  };
  await saveStartupView(first, {
    ...snapshot,
    route: { collectionId: IMPORTED.id },
    anchor: row.id,
    rows: [row],
  });
  expect(await readStartupView(first)).toMatchObject({
    route: { collectionId: IMPORTED.id },
    rows: [row],
  });
});
