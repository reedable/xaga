import {
  articleButton,
  control,
  expect,
  openArticle,
  reader,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";

test("Trash preserves the current article while moving and restoring it", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "filter-all").click();
  await openArticle(page, garden);
  const articleRow = articleButton(page, garden);
  const move = async () => {
    await control(page, "button", "share").click();
    await control(page, "menuitem", "move-article-to-trash").click();
  };

  await move();
  const restore = control(page, "button", "restore-article");
  await expect(restore).toBeVisible();
  await expect(restore).toHaveAccessibleName(/\S/);
  await control(page, "button", "share").click();
  await expect(control(page, "menuitem", "toggle-read")).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(articleRow.getByTestId("article-in-trash")).toBeVisible();
  await expect(
    reader(page).getByRole("heading", { name: garden })
  ).toBeVisible();

  await restore.click();
  await expect(restore).toHaveCount(0);
  await expect(articleRow.getByTestId("article-in-trash")).toHaveCount(0);
  await expect(articleRow).toBeVisible();
  await move();
  await expect(restore).toBeVisible();

  await page.getByTestId("trash").click();
  await openArticle(page, garden);
  await control(page, "button", "empty-trash").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toHaveAccessibleName(/\S/);
  await expect(dialog).toContainText("1");
  await control(dialog, "button", "confirm-empty-trash").click();
  await expect(dialog).toHaveCount(0);
  await expect(articleRow).toHaveCount(0);
  await expect(restore).toHaveCount(0);
  await expect(control(page, "button", "empty-trash")).toBeVisible();
});
