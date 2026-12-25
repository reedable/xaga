import { expect, it } from "vitest";
import samples from "./generated/samples.json";
import * as schemas from "./generated/schemas";

const cases = Object.entries(samples).flatMap(([name, values]) =>
  values.map((value, index) => ({ name, index, value }))
);

it.each(cases)("accepts what Rust sends: $name $index", ({ name, value }) => {
  const schema = schemas[`${name}Schema` as keyof typeof schemas];
  // Equality also fails if the schema drops a field that Rust sends.
  expect(schema.parse(value)).toEqual(value);
});

it("rejects a Tag whose ID is not a version 4 UUID, or with no name", () => {
  const id = "11111111-0000-4000-8000-000000000000";
  expect(schemas.tagSchema.safeParse({ id, name: "Tag" }).success).toBe(true);
  expect(schemas.tagSchema.safeParse({ id: "x", name: "Tag" }).success).toBe(
    false
  );
  expect(schemas.tagSchema.safeParse({ id, name: "" }).success).toBe(false);
});
