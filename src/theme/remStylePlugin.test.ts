import { compile, middleware, serialize, stringify } from "stylis";
import { expect, it } from "vitest";
import { remStylePlugin, toRem } from "./remStylePlugin";

const render = (css: string) =>
  serialize(compile(css), middleware([remStylePlugin, stringify]));

it("converts px lengths to rem", () => {
  expect(toRem("8px 12px")).toBe("0.5rem 0.75rem");
  expect(toRem("-14px")).toBe("-0.875rem");
  expect(toRem("calc(100% - 32px)")).toBe("calc(100% - 2rem)");
});

it("converts the sizes MUI holds in custom properties", () => {
  expect(render(".a{--_caret:32px;}")).toBe(".a{--_caret:2rem;}");
});

it("keeps hairlines, quoted text, and URLs", () => {
  expect(toRem("1px 0.5px")).toBe("1px 0.5px");
  expect(toRem('"16px" url(a16px.png) 16px')).toBe(
    '"16px" url(a16px.png) 1rem'
  );
});

it("rewrites sizes and leaves lines, corners, and conditions", () => {
  expect(
    render(
      "@media (min-width:600px){.a{padding:8px;border:2px solid;border-radius:4px;box-shadow:0 2px 4px;--Paper-shadow:0 2px 4px;}}"
    )
  ).toBe(
    "@media (min-width:600px){.a{padding:0.5rem;border:2px solid;border-radius:4px;box-shadow:0 2px 4px;--Paper-shadow:0 2px 4px;}}"
  );
});
