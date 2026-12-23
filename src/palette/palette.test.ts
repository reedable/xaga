import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { paletteAttribute } from "./layers";

const macos = readFileSync("src/palette/macos.css", "utf8");
const xaga = readFileSync("src/palette/xaga.css", "utf8").replace(
  /\/\*[\s\S]*?\*\//g,
  ""
);

/** The custom properties that a stylesheet sets for one theme. */
function definitions(css: string, theme: "light" | "dark") {
  const start = css.indexOf(`[data-theme="${theme}"] {`);
  if (start < 0) return new Set<string>();
  const block = css.slice(start, css.indexOf("}", start));
  return new Set(block.match(/--[\w-]+(?=:)/g));
}

it("defines the same macOS colors in both themes", () => {
  const light = definitions(macos, "light");
  expect(light.size).toBeGreaterThan(0);
  expect(definitions(macos, "dark")).toEqual(light);
});

it.each(["light", "dark"] as const)(
  "only overrides macOS colors in the %s theme, so the layer can be turned off",
  (theme) => {
    const shared = macos.slice(0, macos.indexOf("[data-theme="));
    const known = new Set([
      ...definitions(macos, theme),
      ...(shared.match(/--[\w-]+(?=:)/g) ?? []),
    ]);
    const overrides = [...definitions(xaga, theme)];
    expect(overrides.filter((name) => !known.has(name))).toEqual([]);
  }
);

it("only overrides macOS widths and spacing, so the layer can be turned off", () => {
  const lengths = (css: string) =>
    new Set(css.match(/--(?:space|width)-[\w-]+(?=:)/g));
  const known = lengths(macos);
  expect(known.size).toBeGreaterThan(0);
  expect([...lengths(xaga)].filter((name) => !known.has(name))).toEqual([]);
});

it("always lists the macOS layer", () => {
  expect(paletteAttribute({ xaga: true })).toBe("macos xaga");
  expect(paletteAttribute({ xaga: false })).toBe("macos");
});
