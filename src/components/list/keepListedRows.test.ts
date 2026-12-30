import { expect, it } from "vitest";
import type { ManagedEntity } from "../../types";
import { keepListedRows } from "./keepListedRows";

const times: Record<string, number> = { new: 5, a: 4, b: 3, c: 2, d: 1 };
const rows = (ids: string) =>
  ids.split(" ").map((id) => ({ id }) as ManagedEntity);
const merged = (previous: string, next: string, dated = true) =>
  keepListedRows(rows(previous), rows(next), ({ id }) =>
    dated ? times[id] : NaN
  )
    .map(({ id }) => id)
    .join(" ");

it("keeps rows that a new reading no longer has where they were", () => {
  expect(merged("a b c d", "a d")).toBe("a b c d");
  expect(merged("a b c", "b c")).toBe("a b c");
});

it("puts newer rows that joined above the kept ones", () => {
  expect(merged("a b c", "new c")).toBe("new a b c");
});

it("keeps rows after their former neighbor in a list without dates", () => {
  expect(merged("a b c", "new a c", false)).toBe("new a b c");
});

it("returns the new reading when nothing is missing", () => {
  const next = rows("new a b");
  expect(keepListedRows(rows("a b"), next, () => NaN)).toBe(next);
});
