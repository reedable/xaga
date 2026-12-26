import { expect, it } from "vitest";
import {
  groupByLocalDay,
  groupByListedDay,
  isDateOrdered,
  undatedLabel,
} from "./dateGroups";

const at = (...args: [number, number, number, number?, number?, number?]) =>
  new Date(...args);
const now = at(2026, 11, 21, 12);

it("groups rows by local calendar day around midnight and keeps order", () => {
  const rows = [
    at(2026, 11, 21, 0, 0, 1),
    at(2026, 11, 20, 23, 59, 59),
    at(2026, 11, 20, 8),
    at(2026, 11, 19, 12),
  ];
  const groups = groupByLocalDay(rows, (row) => row, now);
  expect(groups.map(({ key, count }) => [key, count])).toEqual([
    ["2026-12-21", 1],
    ["2026-12-20", 2],
    ["2026-12-19", 1],
  ]);
});

it("distinguishes years and puts undated rows in a final group", () => {
  const rows = [at(2026, 0, 5, 9), at(2025, 0, 5, 9), null, undefined];
  const groups = groupByLocalDay(rows, (row) => row, now);
  expect(groups.map(({ key }) => key)).toEqual([
    "2026-01-05",
    "2025-01-05",
    "undated",
  ]);
  expect(groups[0].label).not.toContain("2026");
  expect(groups[1].label).toContain("2025");
  expect(groups[2]).toMatchObject({ label: undatedLabel, count: 2 });
});

it("treats an invalid date as undated", () => {
  const groups = groupByLocalDay([new Date("nope")], (row) => row, now);
  expect(groups).toEqual([{ key: "undated", label: undatedLabel, count: 1 }]);
});

it("groups only lists ordered by date", () => {
  expect(isDateOrdered({})).toBe(true);
  expect(isDateOrdered({ topic: true, topicSort: "timestamp" })).toBe(true);
  expect(isDateOrdered({ topic: true, topicSort: "similarity" })).toBe(false);
  expect(isDateOrdered({ article: true })).toBe(false);
  expect(isDateOrdered({ trash: true })).toBe(false);
});

it("names today and yesterday, then uses calendar dates, for visits", () => {
  const firstOfYear = at(2027, 0, 1, 0, 30);
  const rows = [
    firstOfYear,
    at(2026, 11, 31, 23, 59),
    at(2026, 11, 31, 0),
    at(2026, 11, 30, 23, 59),
  ];
  const groups = groupByListedDay(
    rows,
    (row) => row.toISOString(),
    firstOfYear
  )!;
  expect(groups.map(({ count }) => count)).toEqual([1, 2, 1]);
  expect(groups[0].label).toBe("Today");
  expect(groups[1].label).toBe("Yesterday");
  expect(groups[2].label).toContain("2026");
});

it("leaves rows ungrouped until every one has a visit", () => {
  const visits = ["2026-12-21T12:00:00Z", undefined];
  expect(groupByListedDay(visits, (row) => row, now)).toBeUndefined();
});
