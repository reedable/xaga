import { addFromSidebar, control, expect, test } from "./fixtures";

test("Edit Feed shows a long description as text without hiding the dialog's buttons", async ({
  page,
}) => {
  await page.goto("/?scenario=feed-description");
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await control(page, "button", "sidebar-feeds-toggle").click();
  const feeds = control(page, "list", "sidebar-feeds-list");
  const edit = control(page, "button", "edit-collection");
  const dialog = page.getByRole("dialog");
  const description = dialog.getByRole("group", { name: "Description" });

  await feeds.getByRole("button", { name: "Field notes", exact: true }).click();
  await edit.click();
  await expect(description).toContainText(
    "observations & ideas for <curious> readers."
  );
  await expect(description.locator("input, textarea, curious")).toHaveCount(0);
  await expect(description).toHaveCSS("user-select", "text");

  await page.setViewportSize({ width: 1440, height: 600 });
  await expect(dialog.getByTestId("save")).toBeInViewport({ ratio: 1 });
  await expect(dialog.getByTestId("cancel")).toBeInViewport({ ratio: 1 });

  await description.focus();
  await page.keyboard.press("End");
  await expect
    .poll(() => description.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(0);
  await dialog.getByTestId("cancel").click();
  await expect(dialog).toBeHidden();
  await page.setViewportSize({ width: 1440, height: 900 });

  await feeds.getByRole("button", { name: "Undescribed", exact: true }).click();
  await edit.click();
  await expect(dialog.getByTestId("feed-url")).toBeVisible();
  await expect(description).toHaveCount(0);
});

test("Add Feed has no description row", async ({ page }) => {
  await page.goto("/?scenario=feed-description");
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await addFromSidebar(page, "add-feed");
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByTestId("feed-url")).toBeVisible();
  await expect(dialog.getByRole("group", { name: "Description" })).toHaveCount(
    0
  );
});
