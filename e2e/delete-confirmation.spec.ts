import { control, expect, selectFilter, startCapture, test } from "./fixtures";
import type { Page } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await startCapture(page);
});

const feeds = (page: Page) =>
  control(page, "list", "sidebar-feeds-list").getByRole("button");

async function openFeedDeletion(page: Page) {
  await control(page, "button", "edit-collection").click();
  await control(page.getByRole("dialog"), "button", "delete").click();
  const confirm = control(page, "button", "confirm-delete");
  await expect(confirm).toBeVisible();
  return confirm;
}

test("deleting a Feed asks first, and Return does not confirm", async ({
  page,
}) => {
  const toggle = control(page, "button", "sidebar-feeds-toggle");
  if ((await toggle.getAttribute("aria-expanded")) !== "true")
    await toggle.click();
  await expect(feeds(page).first()).toBeVisible();
  const count = await feeds(page).count();
  await feeds(page).first().click();

  let confirm = await openFeedDeletion(page);
  await page.keyboard.press("Enter");
  await expect(confirm).toBeVisible();
  // Escape closes only the alert, and leaves the form open.
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(control(page, "button", "save")).toBeVisible();
  await control(page, "button", "cancel").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(feeds(page)).toHaveCount(count);

  confirm = await openFeedDeletion(page);
  await confirm.click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(feeds(page)).toHaveCount(count - 1);
  // The Feed's articles stay in the library.
  await control(page, "button", "all-items").click();
  await selectFilter(page, "all");
  await expect(
    page.getByTestId("entity-list-scroller").getByRole("button").first()
  ).toBeVisible();
});
