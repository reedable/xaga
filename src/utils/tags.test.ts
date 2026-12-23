import { expect, it } from "vitest";
import {
  groupTagsByFirstCharacter,
  resolveMergedTagIds,
  retainTagMerges,
  sortTagsByName,
  tagChosenByName,
  textBeforeTag,
} from "./tags";

it("retains every losing identity when the same survivor wins successive merges", () => {
  const merge = (
    sourceId: string,
    destinationId: string,
    survivorId: string
  ) => ({ sourceId, destinationId, survivorId, destinationName: "Name" });
  let history = retainTagMerges([], [merge("a", "b", "a")]);
  history = retainTagMerges(history, [merge("a", "c", "a")]);
  history = retainTagMerges(history, [merge("a", "d", "d")]);
  expect(
    resolveMergedTagIds(["b", "c", "a", "d", "unrelated"], history)
  ).toEqual(["d", "unrelated"]);
});

it("groups symbols by symbol, then all digit-first tags, then all other tags", () => {
  const names = [
    "beta",
    "Alpha",
    "alpine",
    "2nd",
    "#b",
    "10th",
    "#a",
    "_x",
    "😀",
    "٣",
    "𝒜",
  ];
  const groups = groupTagsByFirstCharacter(
    names.map((name) => ({ id: name, title: name, __kind: "tag" as const }))
  );
  const keys = groups.map(({ key }) => key);
  const symbolKeys = ["#", "_", "😀"];
  expect(keys.slice(0, symbolKeys.length).sort()).toEqual(symbolKeys.sort());
  expect(keys).toHaveLength(symbolKeys.length + 2);
  const [digits, others] = groups.slice(symbolKeys.length);
  expect(digits!.tags.map(({ title }) => title)).toEqual(
    sortTagsByName(
      ["2nd", "10th", "٣"].map((name) => ({
        id: name,
        title: name,
        __kind: "tag" as const,
      }))
    ).map(({ title }) => title)
  );
  expect(others!.tags.map(({ title }) => title)).toEqual(
    sortTagsByName(
      ["beta", "Alpha", "alpine", "𝒜"].map((name) => ({
        id: name,
        title: name,
        __kind: "tag" as const,
      }))
    ).map(({ title }) => title)
  );
  const byKey = new Map(
    groups.map(({ key, tags }) => [key, tags.map(({ title }) => title)])
  );
  expect(byKey.get("#")).toEqual(["#a", "#b"]);
  expect(byKey.get("_")).toEqual(["_x"]);
  expect(groups.map(({ tags }) => tags.length).reduce((a, b) => a + b)).toBe(
    names.length
  );
});

it("omits the digit and other groups when no tag belongs to them", () => {
  expect(
    groupTagsByFirstCharacter([
      { id: "1", title: "#x", __kind: "tag" as const },
    ]).map(({ key }) => key)
  ).toEqual(["#"]);
  expect(groupTagsByFirstCharacter([])).toEqual([]);
});

it("does not normalize names when grouping", () => {
  const composed = "\u00e9clair";
  const decomposed = "e\u0301clair";
  const [group] = groupTagsByFirstCharacter([
    { id: "1", title: composed, __kind: "tag" as const },
    { id: "2", title: decomposed, __kind: "tag" as const },
  ]);
  expect(new Set(group!.tags.map(({ title }) => title))).toEqual(
    new Set([composed, decomposed])
  );
});

it("sorts tags by name without reordering the input", () => {
  const tags = [
    { id: "1", title: "banana", __kind: "tag" as const },
    { id: "2", title: "Apple", __kind: "tag" as const },
    { id: "3", title: "apricot", __kind: "tag" as const },
  ];
  const sorted = sortTagsByName(tags);
  expect(sorted.map(({ title }) => title)).toEqual(
    [...tags.map(({ title }) => title)].sort((a, b) => a.localeCompare(b))
  );
  expect(sorted).not.toBe(tags);
  expect(tags.map(({ id }) => id)).toEqual(["1", "2", "3"]);
});

it("chooses the exact name, or else the only tag that contains it", () => {
  const tags = ["js", "json", "Research"].map((title) => ({
    id: title,
    title,
    __kind: "tag" as const,
  }));
  const chosen = (name: string) => tagChosenByName(tags, name)?.title;
  expect(chosen("jso")).toBe("json");
  expect(chosen(" JS ")).toBe("js");
  expect(chosen("j")).toBeUndefined();
  expect(chosen("xyz")).toBeUndefined();
  expect(chosen(" ")).toBeUndefined();
  expect(tagChosenByName(tags.slice(0, 1), "")).toBeUndefined();
});

it("gives a tag as many of the last words as its name contains", () => {
  const tag = (title: string) => ({
    __kind: "tag" as const,
    id: title,
    title,
  });
  expect(textBeforeTag("swamp home", tag("homework"))).toBe("swamp ");
  expect(textBeforeTag("swamp HOME off", tag("Home office"))).toBe("swamp ");
  expect(textBeforeTag("swamp home off", tag("office"))).toBe("swamp home ");
  expect(textBeforeTag("home", tag("home"))).toBe("");
  // Only the end of the text looks for a tag.
  expect(textBeforeTag("home swamp", tag("home"))).toBeUndefined();
  expect(textBeforeTag("  ", tag("home"))).toBeUndefined();
});
