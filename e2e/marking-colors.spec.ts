import {
  selectFilterFromMenu,
  test,
  expect,
  startCapture,
  openArticle,
  articleButton,
  reader,
  control,
  setSidebarVisible,
} from "./fixtures";

const garden = "A garden for every season";

test("Bookmark colors update the open list without reloading the reader", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  const document = await reader(page).locator("article").elementHandle();
  const toggle = control(page, "button", "bookmark-toggle");
  const palette = control(page, "dialog", "bookmark-palette");
  await toggle.click();
  await control(palette, "button", "green").click();
  await expect(articleButton(page, garden)).toHaveAttribute(
    "data-bookmark-color",
    "green"
  );
  await toggle.click();
  await expect(control(palette, "button", "green")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(palette, "button", "violet").click();
  await toggle.click();
  await expect(control(palette, "button", "violet")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(palette, "button", "delete-marking").click();
  await control(palette, "button", "confirm-delete-marking").click();
  await expect(articleButton(page, garden)).toHaveAttribute(
    "data-bookmark-color",
    ""
  );
  expect(await document!.evaluate((node) => node.isConnected)).toBe(true);
});

test("Recoloring from the annotation pop-up preserves the selected passage and comment", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 700, height: 900 });
  await startCapture(page);
  await setSidebarVisible(page, false);
  await openArticle(page, garden);
  await reader(page).locator("article p").first().click({ clickCount: 3 });
  await control(page, "button", "blue").click();
  const comment = "Keep this observation";
  await control(page, "textbox", "annotation-comment").fill(comment);
  await selectFilterFromMenu(page, "saved");
  const passage = page.getByRole("button", { name: /^Small changes/ });
  await passage.click();
  await expect(passage).toHaveClass(/Mui-selected/);
  await reader(page).locator("mark").first().click();
  await expect(control(page, "button", "blue")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  const mark = reader(page).locator("mark").first();
  const oldId = await mark.getAttribute("data-ann-id");
  const document = await reader(page).locator("article").elementHandle();
  await control(page, "button", "red").click();
  await expect(control(page, "button", "red")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await expect(mark).not.toHaveAttribute("data-ann-id", oldId!);
  expect(await document!.evaluate((node) => node.isConnected)).toBe(true);
  await expect(passage).toHaveClass(/Mui-selected/);
  await expect(control(page, "textbox", "annotation-comment")).toHaveValue(
    comment
  );
  await expect(control(page, "button", "red")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(page, "button", "delete-marking").click();
  await control(page, "button", "confirm-delete-marking").click();
  await expect(reader(page).locator("mark")).toHaveCount(0);
  await expect(passage).toHaveCount(0);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
});
