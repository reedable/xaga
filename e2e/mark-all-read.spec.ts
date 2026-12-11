import {
  test,
  expect,
  control,
  articleButton,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

for (const [scenario, remaining] of [
  ["", 0],
  ["mark-read-failure", 1],
] as const) {
  test(`Mark all read keeps the list and counts what was saved ${scenario}`, async ({
    page,
  }) => {
    await page.goto(`/?scenario=${scenario}`);
    await waitForCaptureReady(page);
    const unread = page
      .getByRole("listitem")
      .filter({ has: control(page, "button", "all-items") })
      .locator("[data-unread-count]");
    await expect(unread).toHaveAttribute("data-unread-count", "2");
    const alerts = page.getByRole("alert");
    await expect(alerts).toHaveCount(0);

    await control(page, "button", "mark-all-read").click();

    await expect(alerts).toHaveCount(remaining);
    if (remaining) {
      await expect(unread).toHaveAttribute("data-unread-count", "1");
    } else {
      await expect(unread).toHaveCount(0);
    }
    // Membership is retained until the list is established again.
    await expect(articleButton(page, garden)).toBeVisible();
    await expect(articleButton(page, water)).toBeVisible();
    await control(page, "button", "filter-all").click();
    await control(page, "button", "filter-unread").click();
    await expect(
      articleButton(page, garden).or(articleButton(page, water))
    ).toHaveCount(remaining);
  });
}
