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

// A frame's title attribute is shown by WebKit as a native tooltip that hovers
// over the article. The frame's accessible name comes from aria-label instead.
test("the reader frame is named without a hover tooltip", async ({ page }) => {
  await page.goto("/?scenario=reader-long-title");
  await openArticle(page, title);
  const frame = page.getByTestId("entry-reader");
  await expect(frame).toHaveAttribute("aria-label", "Entry reader");
  await expect(frame).not.toHaveAttribute("title");
});
