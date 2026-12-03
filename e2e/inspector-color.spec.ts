import {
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

test("Inspector article colors update the open list and toolbar without reloading the reader", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  const document = await reader(page).locator("article").elementHandle();
  await control(page, "tab", "inspector-color").click();
  const palette = control(page, "group", "inspector-palette");
  await control(palette, "button", "green").click();
  await expect(control(palette, "button", "green")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await expect(articleButton(page, garden)).toHaveAttribute(
    "data-bookmark-color",
    "green"
  );
  await control(page, "button", "bookmark-toggle").click();
  const toolbar = control(page, "dialog", "bookmark-palette");
  await expect(control(toolbar, "button", "green")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(toolbar, "button", "violet").click();
  await expect(control(palette, "button", "violet")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(palette, "button", "remove-marking").click();
  await control(palette, "button", "confirm-remove").click();
  await expect(articleButton(page, garden)).toHaveAttribute(
    "data-bookmark-color",
    ""
  );
  expect(await document!.evaluate((node) => node.isConnected)).toBe(true);
});

test("Inspector recoloring follows a selected passage and preserves its comment in the narrow drawer", async ({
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
  await control(page, "button", "filter-saved").click();
  const passage = page.getByRole("button", { name: /^Small changes/ });
  await passage.click();
  await expect(passage).toHaveClass(/Mui-selected/);
  await reader(page).locator("mark").first().click();
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-color").click();
  const palette = control(drawer, "group", "inspector-palette");
  await expect(control(palette, "button", "blue")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  const mark = reader(page).locator("mark").first();
  const oldId = await mark.getAttribute("data-ann-id");
  const document = await reader(page).locator("article").elementHandle();
  await control(palette, "button", "red").click();
  await expect(control(palette, "button", "red")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await expect(mark).not.toHaveAttribute("data-ann-id", oldId!);
  expect(await document!.evaluate((node) => node.isConnected)).toBe(true);
  await control(drawer, "button", "close-details").click();
  await expect(passage).toHaveClass(/Mui-selected/);
  await expect(control(page, "textbox", "annotation-comment")).toHaveValue(
    comment
  );
  await expect(control(page, "button", "red")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(page, "button", "annotation-details").click();
  await expect(control(palette, "button", "red")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(palette, "button", "remove-marking").click();
  await control(palette, "button", "confirm-remove").click();
  await expect(reader(page).locator("mark")).toHaveCount(0);
  await control(drawer, "button", "close-details").click();
  await expect(passage).toHaveCount(0);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
});

test("Inspector color remains visible and disabled in read-only mode", async ({
  page,
}) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await setSidebarVisible(page, false);
  await control(page, "button", "filter-all").click();
  await openArticle(page, "Making room for a workshop");
  await control(page, "button", "article-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-color").click();
  const palette = control(drawer, "group", "inspector-palette");
  await expect(palette.locator('[aria-pressed="true"]')).toHaveCount(1);
  for (const button of await palette.getByRole("button").all())
    await expect(button).toBeDisabled();
  await control(drawer, "button", "close-details").click();
  await reader(page).locator("mark").first().click();
  await control(page, "button", "annotation-details").click();
  await control(drawer, "tab", "inspector-color").click();
  await expect(palette.locator('[aria-pressed="true"]')).toHaveCount(1);
  for (const button of await palette.getByRole("button").all())
    await expect(button).toBeDisabled();
});
