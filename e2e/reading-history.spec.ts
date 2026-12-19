import {
  selectFilter,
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
  const actions = control(page, "list", "sidebar-history-list").getByLabel(
    "Actions for Today",
    { exact: true }
  );
  await control(page, "button", "history:today").hover();
  await actions.click();
  await expect(page.getByRole("menuitem")).toHaveCount(1);
  await control(page, "menuitem", "collection-shortcut").click();
  await page.getByTestId("shortcut-location").selectOption("root");
  await control(page, "button", "save-shortcut").click();
  await expect(actions).toBeFocused();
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
