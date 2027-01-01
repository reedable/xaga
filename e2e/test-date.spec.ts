import type { Page } from "@playwright/test";
import { expect, startCapture, test, testStart } from "./fixtures";

/** How long after the start of the test the page believes it is. */
const elapsed = async (page: Page) =>
  (await page.evaluate(() => Date.now())) - testStart.getTime();

test("every page starts at the fixed date, whatever the real date is", async ({
  page,
  context,
}) => {
  await startCapture(page);
  const second = await context.newPage();
  await startCapture(second);
  for (const opened of [page, second]) {
    expect(await elapsed(opened)).toBeGreaterThanOrEqual(0);
    expect(await elapsed(opened)).toBeLessThan(60_000);
  }

  // Time still passes, and a reload does not turn it back.
  const before = await elapsed(page);
  await expect.poll(() => elapsed(page)).toBeGreaterThan(before);
  await page.reload();
  expect(await elapsed(page)).toBeGreaterThan(before);
});
