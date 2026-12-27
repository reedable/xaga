import { control, expect, reader, test, waitForCaptureReady } from "./fixtures";

const feedTitle = "Notes on <canvas>";
const articleTitle = "Drawing with <canvas>";

test("shows a hostile Feed's data as clean text", async ({ page }) => {
  await page.goto("/?scenario=hostile-feed");
  await waitForCaptureReady(page);

  await control(page, "button", "sidebar-feeds-toggle").click();
  await control(page, "list", "sidebar-feeds-list")
    .getByRole("button", { name: feedTitle, exact: true })
    .click();
  await expect(
    control(page, "combobox", "collection-selector")
      .or(page.getByTestId("all-items").filter({ hasText: feedTitle }))
      .first()
  ).toContainText(feedTitle);

  await control(page, "button", "edit-collection").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("textbox", { name: "Name" })).toHaveValue(
    feedTitle
  );
  await expect(dialog.getByRole("group", { name: "Description" })).toHaveText(
    "All about <canvas>"
  );
  await dialog.getByTestId("cancel").click();
  await expect(dialog).toBeHidden();

  await page
    .getByRole("button")
    .filter({ hasText: articleTitle })
    .first()
    .click();
  const article = reader(page);
  await expect(article.locator("h1")).toHaveText(articleTitle);
  await expect(article.locator("h1")).toBeVisible();
  await expect(article.locator(".xaga-reader-byline")).toContainText(
    "By Jane Doe"
  );
  await expect(article.locator("article p")).toHaveText("Learn shapes");
  await expect(article.locator("article p")).toHaveCSS("position", "static");
  await expect(
    article.locator("article :is(style, form, input, button, script)")
  ).toHaveCount(0);

  expect(await page.evaluate(() => "stolen" in window)).toBe(false);
});
