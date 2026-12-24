import { test, expect, openArticle, reader } from "./fixtures";

const title =
  "The Brooklyn Bridge Should Have Been Impossible in 1870: The Extraordinary Engineering Feat That Changed New York";

test("nothing overlaps a wrapped title", async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1000 });
  await page.goto("/?scenario=reader-long-title");
  await openArticle(page, title);
  await expect(reader(page).locator("p.xaga-reading-time")).toBeVisible();
  const geometry = await reader(page)
    .locator("body")
    .evaluate(() => {
      const heading = document
        .querySelector("header > .xaga-reader-heading > h1")!
        .getBoundingClientRect();
      const estimate = document
        .querySelector("header > .xaga-reading-time")!
        .getBoundingClientRect();
      const { lineHeight } = getComputedStyle(
        document.querySelector(".xaga-reader-title")!
      );
      return {
        headingBottom: heading.bottom,
        estimateTop: estimate.top,
        lines: Math.round(heading.height / parseFloat(lineHeight)),
      };
    });
  expect(geometry.lines).toBeGreaterThan(2);
  expect(geometry.estimateTop).toBeGreaterThanOrEqual(
    geometry.headingBottom - 0.5
  );
});

for (const width of [2560, 1000]) {
  test(`the heading lines up with the article in a ${width}px window`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 1000 });
    await page.goto("/?scenario=reader-long-title");
    await openArticle(page, title);
    const edges = await reader(page)
      .locator("body")
      .evaluate(() =>
        [
          "header > .xaga-reader-heading > h1",
          "header > .xaga-reading-time",
          "article",
        ].map((selector) => {
          const box = document.querySelector(selector)!.getBoundingClientRect();
          return { left: box.left, right: box.right };
        })
      );
    const [heading, ...others] = edges;
    for (const other of others) {
      expect(heading!.left).toBeCloseTo(other.left, 0);
      expect(heading!.right).toBeCloseTo(other.right, 0);
    }
  });
}

// A frame's title attribute is shown by WebKit as a native tooltip that hovers
// over the article. The frame's accessible name comes from aria-label instead.
test("the reader frame is named without a hover tooltip", async ({ page }) => {
  await page.goto("/?scenario=reader-long-title");
  await openArticle(page, title);
  const frame = page.getByTestId("entry-reader");
  await expect(frame).toHaveAttribute("aria-label", "Entry reader");
  await expect(frame).not.toHaveAttribute("title");
});

for (const height of [1000, 300]) {
  test(`the heading scrolls away with the article in a ${height}px window`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1100, height });
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.goto("/?scenario=reader-long-title");
    await openArticle(page, title);
    const result = await reader(page)
      .locator("body")
      .evaluate(async () => {
        const text = document.querySelector(".xaga-reader-title")!;
        const cut = text.scrollHeight - text.clientHeight;
        const heading = document.querySelector(
          "header > .xaga-reader-heading > h1"
        )!;
        const before = heading.getBoundingClientRect();
        // The fixture is too short to scroll far.
        document.querySelector("article")!.style.minHeight = "3000px";
        window.scrollTo({ top: 1000, behavior: "instant" });
        await new Promise(requestAnimationFrame);
        const after = heading.getBoundingClientRect();
        return {
          cut,
          moved: before.top - after.top,
          heightChange: after.height - before.height,
        };
      });
    expect(result.moved).toBeCloseTo(1000, 0);
    expect(result.heightChange).toBeCloseTo(0, 0);
    // The whole title shows, not only its first line.
    expect(result.cut).toBeLessThanOrEqual(1);
  });
}
