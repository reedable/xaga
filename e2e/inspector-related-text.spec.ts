import { expect, openArticle, test, waitForCaptureReady } from "./fixtures";

// The Related list's date and source line is secondary text: 0.75rem, smaller
// than the 0.8125em title above it. MUI's own text size must not win over it.
test("Related items show the date and source smaller than the title", async ({
  page,
}) => {
  await page.goto("/?scenario=reader-overflow");
  await waitForCaptureReady(page);
  await openArticle(page, "A garden for every season");
  const item = page
    .locator("aside")
    .getByRole("tabpanel")
    .filter({ has: page.getByRole("list") })
    .getByRole("button")
    .first();
  await expect(item).toBeVisible();
  const sizes = await item.evaluate((element) => {
    const size = (selector: string) =>
      parseFloat(getComputedStyle(element.querySelector(selector)!).fontSize);
    return {
      title: size("[class*='Primary']"),
      byline: size("[class*='Secondary']"),
      root: parseFloat(getComputedStyle(document.documentElement).fontSize),
    };
  });
  expect(sizes.byline).toBeCloseTo(0.75 * sizes.root, 1);
  expect(sizes.byline).toBeLessThan(sizes.title);
});
