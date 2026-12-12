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
  await expect(restore).toBeFocused();
  const back = control(page, "button", "back");
  await expect(back).toBeVisible();
  const toolbar = back.locator("xpath=..");
  for (const id of ["refresh", "share", "bookmark-toggle", "article-details"])
    await expect(control(toolbar, "button", id)).toHaveCount(0);

  const view = control(page, "combobox", "article-view");
  const toolbarStatus = restore.locator("xpath=preceding-sibling::*[1]");
  await expect(toolbarStatus).toHaveAttribute("role", "status");
  const viewBox = (await view.boundingBox())!;
  const statusBox = (await toolbarStatus.boundingBox())!;
  const restoreBox = (await restore.boundingBox())!;
  expect(statusBox.x).toBeGreaterThanOrEqual(viewBox.x + viewBox.width);
  expect(restoreBox.x).toBeGreaterThanOrEqual(statusBox.x + statusBox.width);
  const fontSize = (locator: typeof view) =>
    locator.evaluate((element) => getComputedStyle(element).fontSize);
  expect(await fontSize(toolbarStatus)).toBe(await fontSize(view));

  const rowStatus = articleRow.getByTestId("article-in-trash");
  await expect(rowStatus).toBeVisible();
  expect(
    await rowStatus.evaluate((element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      return range.getClientRects().length;
    })
  ).toBe(1);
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
  await articleRow.click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await expect(restore).toBeEnabled();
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
