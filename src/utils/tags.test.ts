import { expect, it } from "vitest";
import {
  groupTagsByFirstCharacter,
  resolveMergedTagIds,
  retainTagMerges,
  sortTagsByName,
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
    names.map((name) => ({ id: name, name }))
  );
  const keys = groups.map(({ key }) => key);
  const symbolKeys = ["#", "_", "😀"];
  expect(keys.slice(0, symbolKeys.length).sort()).toEqual(symbolKeys.sort());
  expect(keys).toHaveLength(symbolKeys.length + 2);
  const [digits, others] = groups.slice(symbolKeys.length);
  expect(digits!.tags.map(({ name }) => name)).toEqual(
    sortTagsByName(
      ["2nd", "10th", "٣"].map((name) => ({ id: name, name }))
    ).map(({ name }) => name)
  );
  expect(others!.tags.map(({ name }) => name)).toEqual(
    sortTagsByName(
      ["beta", "Alpha", "alpine", "𝒜"].map((name) => ({ id: name, name }))
    ).map(({ name }) => name)
  );
  const byKey = new Map(
    groups.map(({ key, tags }) => [key, tags.map(({ name }) => name)])
  );
  expect(byKey.get("#")).toEqual(["#a", "#b"]);
  expect(byKey.get("_")).toEqual(["_x"]);
  expect(groups.map(({ tags }) => tags.length).reduce((a, b) => a + b)).toBe(
    names.length
  );
});

it("omits the digit and other groups when no tag belongs to them", () => {
  expect(
    groupTagsByFirstCharacter([{ id: "1", name: "#x" }]).map(({ key }) => key)
  ).toEqual(["#"]);
  expect(groupTagsByFirstCharacter([])).toEqual([]);
});

it("does not normalize names when grouping", () => {
  const composed = "\u00e9clair";
  const decomposed = "e\u0301clair";
  const [group] = groupTagsByFirstCharacter([
    { id: "1", name: composed },
    { id: "2", name: decomposed },
  ]);
  expect(new Set(group!.tags.map(({ name }) => name))).toEqual(
    new Set([composed, decomposed])
  );
});

it("sorts tags by name without reordering the input", () => {
  const tags = [
    { id: "1", name: "banana" },
    { id: "2", name: "Apple" },
    { id: "3", name: "apricot" },
  ];
  const sorted = sortTagsByName(tags);
  expect(sorted.map(({ name }) => name)).toEqual(
    [...tags.map(({ name }) => name)].sort((a, b) => a.localeCompare(b))
  );
  expect(sorted).not.toBe(tags);
  expect(tags.map(({ id }) => id)).toEqual(["1", "2", "3"]);
});
