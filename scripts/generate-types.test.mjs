import assert from "node:assert/strict";
import test from "node:test";
import { currentSchemas, expectedSchemas } from "./generate-types.mjs";

test("generated schemas match the generated types", () => {
  assert.equal(
    currentSchemas(),
    expectedSchemas(),
    "Run `npm run types:generate`."
  );
});
