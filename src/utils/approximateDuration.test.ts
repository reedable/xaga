import { expect, it } from "vitest";
import { approximateDuration } from "./approximateDuration";

it.each([
  [0, "less than a minute"],
  [59, "less than a minute"],
  [60, "about a minute"],
  [61, "about 2 minutes"],
  [9 * 60, "about 9 minutes"],
  [11 * 60, "about 15 minutes"],
  [55 * 60, "about 55 minutes"],
  [56 * 60, "about an hour"],
  [61 * 60, "about 1.5 hours"],
  [2.2 * 3600, "about 2.5 hours"],
])("describes %d seconds", (seconds, text) => {
  expect(approximateDuration(seconds)).toBe(text);
});
