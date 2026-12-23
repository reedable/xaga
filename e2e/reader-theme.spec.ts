import { expect, openArticle, reader, startCapture, test } from "./fixtures";

const garden = "A garden for every season";

for (const theme of ["light", "dark"] as const) {
  test(`an explicit ${theme} theme colors the article whatever the system appearance`, async ({
    page,
  }) => {
    const root = reader(page).locator("html");
    const readColors = async (colorScheme: "light" | "dark") => {
      await page.emulateMedia({ colorScheme });
      await startCapture(page, theme);
      await openArticle(page, garden);
      return root.evaluate((element) => {
        const link = element.ownerDocument.createElement("a");
        link.href = "https://example.test/";
        element.ownerDocument.querySelector("article")!.append(link);
        const { backgroundColor, color } = getComputedStyle(element);
        return { backgroundColor, color, link: getComputedStyle(link).color };
      });
    };

    const matching = await readColors(theme);
    const opposite = await readColors(theme === "dark" ? "light" : "dark");
    expect(opposite).toEqual(matching);

    // The article sits on the same surface as the panes around it.
    const surface = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor
    );
    const painted = await root.evaluate((element, expected) => {
      const context = document.createElement("canvas").getContext("2d")!;
      const toPixel = (color: string) => {
        context.fillStyle = color;
        context.fillRect(0, 0, 1, 1);
        return [...context.getImageData(0, 0, 1, 1).data];
      };
      return {
        article: toPixel(getComputedStyle(element).backgroundColor),
        surface: toPixel(expected),
      };
    }, surface);
    expect(painted.article).toEqual(painted.surface);
  });
}

test("increased contrast keeps lliwio's black background in the dark theme", async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: "light", contrast: "more" });
  await startCapture(page, "dark");
  await openArticle(page, garden);
  await expect(reader(page).locator("html")).toHaveCSS(
    "background-color",
    "oklch(0 0 0)"
  );
});

for (const theme of ["light", "dark"] as const) {
  test(`the reading progress line uses the app's accent in the ${theme} theme`, async ({
    page,
  }) => {
    await page.emulateMedia({
      colorScheme: theme,
      reducedMotion: "no-preference",
    });
    await startCapture(page, theme);
    await openArticle(page, garden);
    const accent = await page.evaluate(() => {
      const probe = document.createElement("div");
      probe.style.color = "var(--accent)";
      document.body.append(probe);
      const { color } = getComputedStyle(probe);
      probe.remove();
      return color;
    });
    const line = await reader(page)
      .locator(".xaga-reader-heading > h1")
      .evaluate((node) => getComputedStyle(node, "::after").borderTopColor);
    expect(line).toBe(accent);
  });
}
