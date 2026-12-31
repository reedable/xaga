import {
  selectFilter,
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
  await selectFilter(page, "all");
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
  for (const id of ["refresh", "share", "bookmark-toggle"])
    await expect(control(toolbar, "button", id)).toHaveCount(0);
  await expect(control(page, "button", "article-details")).toBeVisible();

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
  const emptyTrash = control(page, "button", "empty-trash");
  await expect(control(page, "button", "mark-all-read")).toHaveCount(0);
  const rowBox = (await articleRow.boundingBox())!;
  const emptyBox = (await emptyTrash.boundingBox())!;
  expect(emptyBox.y).toBeGreaterThan(rowBox.y + rowBox.height);
  await emptyTrash.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toHaveAccessibleName(/\S/);
  await expect(dialog).toContainText("1");
  await control(dialog, "button", "confirm-empty-trash").click();
  await expect(dialog).toHaveCount(0);
  await expect(articleRow).toHaveCount(0);
  await expect(restore).toHaveCount(0);
  await expect(control(page, "button", "empty-trash")).toBeVisible();
});

test("the menu of the Trash row empties Trash", async ({ page }) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();
  await expect(control(page, "button", "restore-article")).toBeVisible();
  const trash = control(page, "button", "trash");
  const dialog = page.getByRole("dialog");

  await trash.click({ button: "right" });
  await control(page, "menuitem", "trash-row-empty").click();
  await control(dialog, "button", "confirm-empty-trash").click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("entry-reader")).toHaveCount(0);

  // Nothing is left to delete.
  await trash.click({ button: "right" });
  await control(page, "menuitem", "trash-row-empty").click();
  await expect(control(dialog, "button", "confirm-empty-trash")).toBeDisabled();
});

test("Inline Inspector shows Related and read-only tag assignments in Trash", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await startCapture(page, "light", "reader-overflow");
  await selectFilter(page, "all");
  await openArticle(page, garden);
  const details = control(page, "button", "article-details");
  const narrowViewport = { width: 560, height: 900 };
  await page.setViewportSize(narrowViewport);
  await expect(details).toBeVisible();
  await page.setViewportSize({ width: 1600, height: 900 });
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();
  await expect(control(page, "button", "restore-article")).toBeVisible();

  const inspector = page.getByRole("complementary", {
    name: "Article details",
  });
  await expect(inspector.getByRole("list").getByRole("button")).toHaveCount(12);
  await control(inspector, "tab", "inspector-tags").click();
  const assigned = inspector.getByRole("button", { name: "Outdoors" });
  await expect(assigned).toHaveAttribute("aria-pressed", "true");
  await expect(assigned).toBeDisabled();
  const unassigned = inspector.getByRole("button", { name: "Projects" });
  await expect(unassigned).toHaveAttribute("aria-pressed", "false");
  await expect(unassigned).toBeDisabled();
  await page.setViewportSize(narrowViewport);
  await expect(inspector).toBeHidden();
  await expect(details).toBeVisible();
  await expect(page.locator("[data-inspector-drawer]")).toBeHidden();
});

test("Restore is the same height as the Reader menu and takes the accent fill", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();

  const restore = control(page, "button", "restore-article");
  await expect(restore).toBeVisible();
  const height = async (locator: typeof restore) =>
    (await locator.boundingBox())!.height;
  const view = page.getByTestId("article-view");
  expect(await height(restore)).toBeCloseTo(await height(view), 1);
  // Its ends are round, as the address bar's are.
  expect(
    await restore.evaluate((element) =>
      parseFloat(getComputedStyle(element).borderRadius)
    )
  ).toBeGreaterThanOrEqual((await height(restore)) / 2);
  expect(
    await restore.evaluate((element) => getComputedStyle(element).fontSize)
  ).toBe(
    await view
      .getByRole("combobox")
      .evaluate((element) => getComputedStyle(element).fontSize)
  );
  expect(
    await restore.evaluate(
      (element) => getComputedStyle(element).backgroundColor
    )
  ).not.toBe("rgba(0, 0, 0, 0)");
});

test("the list footer is as tall as a Sidebar section header", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  const height = async (selector: string) =>
    (await page.locator(selector).first().boundingBox())!.height;
  expect(await height('[data-testid="list-footer"]')).toBe(
    await height("[data-sidebar-section-header]")
  );
});
