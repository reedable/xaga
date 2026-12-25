import {
  libraryFilter,
  selectFilter,
  shareAction,
  articleButton,
  control,
  expect,
  openArticle,
  reader,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";
const workshop = "Making room for a workshop";

async function openSettings(page: import("@playwright/test").Page) {
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  return settings;
}

async function chooseToday(page: import("@playwright/test").Page) {
  await control(page, "button", "sidebar-history-toggle").click();
  await control(page, "button", "history:today").click();
}

async function expectArticle(
  page: import("@playwright/test").Page,
  title: string
) {
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    title
  );
}

test("records successful opens after opt-in and leaves visit order unchanged when opened from History", async ({
  page,
}) => {
  await startCapture(page);
  await expect(control(page, "button", "sidebar-history-toggle")).toHaveCount(
    0
  );
  await selectFilter(page, "all");
  await openArticle(page, workshop);
  const settings = await openSettings(page);
  const enabled = control(settings, "switch", "reading-history");
  const clear = control(settings, "button", "clear-reading-history");
  await expect(enabled).not.toBeChecked();
  await expect(clear).toBeDisabled();
  await enabled.check();
  await expect(clear).toBeEnabled();
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await openArticle(page, water);
  await chooseToday(page);
  await expect(articleButton(page, workshop)).toHaveCount(0);
  await openArticle(page, garden);
  const rows = page.getByTestId("entity-list-scroller");
  await expect(rows.getByRole("button").first()).toHaveAccessibleName(
    new RegExp(`^${water} `)
  );
  // The row's menu adds its shortcut, as other collection rows do.
  const today = control(page, "button", "history:today");
  await today.click({ button: "right" });
  await expect(page.getByRole("menuitem")).toHaveCount(1);
  await control(page, "menuitem", "collection-shortcut").click();
  await page.getByTestId("shortcut-location").selectOption("root");
  await control(page, "button", "save-shortcut").click();
  await expect(today).toBeFocused();
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  const shortcut = control(page, "button", "shortcut:history:today");
  await expect(shortcut).toBeVisible();
  await enabled.uncheck();
  await expect(shortcut).toHaveCount(0);
  await enabled.check();
  await expect(shortcut).toBeVisible();
  await enabled.uncheck();
  await expect(clear).toBeEnabled();
  await clear.click();
  await control(settings, "button", "confirm-clear-reading-history").click();
  await expect(clear).toBeDisabled();
  await expect(control(page, "button", "sidebar-history-toggle")).toHaveCount(
    0
  );
});

test("resumes from the saved Back and Forward position in a fresh window", async ({
  page,
}) => {
  // Four full page loads can exceed the default budget on a slow CI runner.
  test.setTimeout(60_000);
  const settings = await openSettings(page);
  await control(settings, "switch", "reading-history").check();
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await openArticle(page, water);
  await openArticle(page, workshop);
  await control(page, "button", "back").click();
  await expectArticle(page, water);
  const restarted = await page.context().newPage();
  await startCapture(restarted);
  await control(restarted, "button", "forward").click();
  await expectArticle(restarted, workshop);
  await control(restarted, "button", "back").click();
  await expectArticle(restarted, water);
  const restartedAgain = await page.context().newPage();
  await startCapture(restartedAgain);
  await control(restartedAgain, "button", "back").click();
  await expectArticle(restartedAgain, garden);
});

test("All keeps an article in Trash in History, and every filter leaves it out", async ({
  page,
}) => {
  const settings = await openSettings(page);
  await control(settings, "switch", "reading-history").check();
  await startCapture(page);
  await selectFilter(page, "all");
  // Unread and Saved, so that only being in Trash can keep it out of a filter.
  await openArticle(page, garden);
  await shareAction(page, "toggle-read");
  await openArticle(page, water);
  await chooseToday(page);
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  const row = articleButton(page, garden);
  const label = row.getByTestId("article-in-trash");
  for (const filter of ["unread", "saved", "all"] as const) {
    await selectFilter(page, filter);
    await expect(row).toBeVisible();
  }
  await openArticle(page, garden);
  await shareAction(page, "move-article-to-trash");
  const restore = control(page, "button", "restore-article");
  await expect(restore).toBeVisible();
  await openArticle(page, water);

  for (const filter of ["unread", "saved"] as const) {
    await selectFilter(page, filter);
    await expect(row).toHaveCount(0);
  }
  await selectFilter(page, "all");
  await expect(rows).toHaveCount(2);
  await expect(label).toBeVisible();
  await expect(
    page
      .locator("[data-collection-count]")
      .and(page.locator('[data-collection-count="2"]'))
  ).not.toHaveCount(0);
  await row.click();
  await expectArticle(page, garden);
  await expect(restore).toBeVisible();

  await libraryFilter(page).fill("garden");
  await expect(row).toHaveCount(0);
  await libraryFilter(page).fill("");
  await expect(label).toBeVisible();
  await restore.click();
  await expect(row).toBeVisible();
  await expect(label).toHaveCount(0);
});
