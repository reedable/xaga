import { compile, middleware, prefixer, serialize, stringify } from "stylis";
import { expect, it } from "vitest";
import { fontWeightPlugin } from "./fontWeightPlugin";

const render = (css: string) =>
  serialize(compile(css), middleware([fontWeightPlugin, prefixer, stringify]));

it("repeats a font weight for icons to inherit", () => {
  expect(render(".a{font-weight:600;color:red;}")).toBe(
    ".a{font-weight:600;--font-weight:600;color:red;}"
  );
});

it("gives a keyword its number", () => {
  expect(render(".a{font-weight:bold;}")).toBe(
    ".a{font-weight:bold;--font-weight:700;}"
  );
});
