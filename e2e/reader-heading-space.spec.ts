import { test, expect, openArticle, reader } from "./fixtures";

const title =
  "The Brooklyn Bridge Should Have Been Impossible in 1870: The Extraordinary Engineering Feat That Changed New York";

test("Reader reserves the full height of a wrapped title so nothing overlaps it", async ({
  page,
}) => {
  await page.setViewportSize({ width: 2560, height: 1000 });
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto("/?scenario=reader-long-title");
  await openArticle(page, title);
  const estimate = reader(page).locator("p.xaga-reading-time");
  await expect(estimate).toBeVisible();
  const geometry = await reader(page)
    .locator("body")
    .evaluate(() => {
      const box = (selector: string) =>
        document.querySelector(selector)!.getBoundingClientRect();
      const heading = box("header > .xaga-reader-heading > h1");
      const spacer = box("header > h1[aria-hidden]");
      const estimate = box("header > .xaga-reading-time");
      return {
        headingBottom: heading.bottom,
        spacerBottom: spacer.bottom,
        estimateTop: estimate.top,
        ruleColor: getComputedStyle(
          document.querySelector("header > .xaga-reader-heading > h1")!,
          "::after"
        ).borderTopColor,
        lines: Math.round(
          heading.height /
            parseFloat(
              getComputedStyle(document.querySelector(".xaga-reader-title")!)
                .lineHeight
            )
        ),
      };
    });
  expect(geometry.ruleColor).not.toBe("rgba(0, 0, 0, 0)");
  expect(geometry.lines).toBeGreaterThan(2);
  expect(geometry.spacerBottom).toBeCloseTo(geometry.headingBottom, 0);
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

test("the heading scrolls away with the article in a short pane", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto("/?scenario=reader-long-title");
  await openArticle(page, title);
  const scrolled = () =>
    reader(page)
      .locator("body")
      .evaluate(async () => {
        const text = document.querySelector(".xaga-reader-title")!;
        const cut = text.scrollHeight - text.clientHeight;
        // The fixture is too short to scroll far.
        document.querySelector("article")!.style.minHeight = "2000px";
        window.scrollTo(0, document.documentElement.scrollHeight);
        await new Promise(requestAnimationFrame);
        const heading = document
          .querySelector("header > .xaga-reader-heading > h1")!
          .getBoundingClientRect();
        window.scrollTo(0, 0);
        return { cut, visible: heading.bottom > 0 };
      });
  await page.setViewportSize({ width: 1100, height: 600 });
  await expect.poll(async () => (await scrolled()).visible).toBe(true);
  await page.setViewportSize({ width: 1100, height: 300 });
  await expect.poll(async () => (await scrolled()).visible).toBe(false);
  // The whole title shows, not only its first line.
  expect((await scrolled()).cut).toBeLessThanOrEqual(1);
});
