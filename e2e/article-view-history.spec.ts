import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  openArticle,
  reader,
  selectFilter,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";
const downloaded = "Downloaded garden body.";

const view = (page: Page) => page.locator('input[name="article-view"]');
const body = (page: Page) => reader(page).locator("article");

async function chooseView(page: Page, value: "summary" | "reader") {
  await page.getByTestId("article-view").getByRole("combobox").click();
  await page
    .getByRole("option")
    .and(page.locator(`[data-value="${value}"]`))
    .click();
  await expect(view(page)).toHaveValue(value);
}

async function recordHistory(page: Page) {
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();
  await settings.close();
}

async function open(page: Page, scenario?: string) {
  await startCapture(page, "light", scenario);
  await selectFilter(page, "all");
}

for (const recording of [true, false]) {
  test(`Back and Forward restore each article's view with recording ${recording ? "on" : "off"}`, async ({
    page,
  }) => {
    if (recording) await recordHistory(page);
    await open(page);
    await openArticle(page, garden);
    await expect(view(page)).toHaveValue("reader");
    await chooseView(page, "summary");
    await openArticle(page, water);
    await expect(view(page)).toHaveValue("reader");

    // One step returns to the other article, so the switch added no entry.
    await control(page, "button", "back").click();
    await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
      garden
    );
    await expect(view(page)).toHaveValue("summary");
    // A switch after Back updates that entry and keeps the Forward one.
    await chooseView(page, "reader");
    await control(page, "button", "forward").click();
    await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
      water
    );
    await expect(view(page)).toHaveValue("reader");
    await chooseView(page, "summary");
    await control(page, "button", "back").click();
    await expect(view(page)).toHaveValue("reader");
    await control(page, "button", "forward").click();
    await expect(view(page)).toHaveValue("summary");
  });

  test(`Back downloads a missing body in Reader with recording ${recording ? "on" : "off"}`, async ({
    page,
  }) => {
    if (recording) await recordHistory(page);
    await open(page, "missing-body-failure");
    await openArticle(page, garden);
    await chooseView(page, "reader");
    // The first download fails and leaves the article open without a body.
    await expect(page.getByRole("alert").first()).toBeVisible();
    await expect(body(page)).not.toContainText(downloaded);
    await openArticle(page, water);
    await control(page, "button", "back").click();
    await expect(view(page)).toHaveValue("reader");
    await expect(body(page)).toContainText(downloaded);
  });
}

test("a fresh window restores the recorded view, and an entry without one uses the default", async ({
  page,
}) => {
  await recordHistory(page);
  await open(page);
  await openArticle(page, garden);
  await chooseView(page, "summary");
  await openArticle(page, water);
  const restarted = await page.context().newPage();
  await startCapture(restarted);
  await control(restarted, "button", "back").click();
  await expect(view(restarted)).toHaveValue("summary");

  // Reproduce history saved before views were recorded.
  await restarted.evaluate(() => {
    const key = "capture-history-navigation";
    const saved = JSON.parse(localStorage.getItem(key)!);
    for (const [, route] of saved) delete route.articleView;
    localStorage.setItem(key, JSON.stringify(saved));
    localStorage.setItem(
      "capture-history-position",
      JSON.stringify({ current: 2, last: 2 })
    );
  });
  const older = await page.context().newPage();
  await startCapture(older);
  await control(older, "button", "back").click();
  await expect(reader(older).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await expect(view(older)).toHaveValue("reader");
});

test("switching to Reader downloads a missing body and shows progress", async ({
  page,
}) => {
  await open(page, "missing-body");
  await openArticle(page, garden);
  await expect(body(page)).not.toContainText(downloaded);
  await chooseView(page, "reader");
  await expect(
    page.getByTestId("article-pane").getByRole("status").first()
  ).toBeAttached();
  await expect(body(page)).toContainText(downloaded);
  await chooseView(page, "summary");
  await expect(body(page)).not.toContainText(downloaded);
  await chooseView(page, "reader");
  await expect(body(page)).toContainText(downloaded);
});

test("a download that finishes after another article opens does not replace it", async ({
  page,
}) => {
  await open(page, "missing-body");
  await openArticle(page, garden);
  await chooseView(page, "reader");
  await openArticle(page, water);
  // Outlast the fixture download before checking what stayed open.
  await page.waitForTimeout(600);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    water
  );
  await expect(body(page)).not.toContainText(downloaded);
});

test("an article in Trash shows a downloaded body", async ({ page }) => {
  await open(page, "missing-body");
  await openArticle(page, garden);
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();
  await expect(control(page, "button", "restore-article")).toBeVisible();
  await chooseView(page, "reader");
  await expect(body(page)).toContainText(downloaded);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a read-only library shows a downloaded body", async ({ page }) => {
  await page.goto("/?scenario=missing-body-read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await selectFilter(page, "all");
  await articleButton(page, garden).click();
  await chooseView(page, "reader");
  await expect(body(page)).toContainText(downloaded);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("an article opened from the saved startup list downloads its body", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-missing-body");
  await page.getByRole("button", { name: "Saved garden row" }).click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await chooseView(page, "reader");
  await expect(body(page)).toContainText(downloaded);
});

test("Back and Forward show each article without waiting for its authors", async ({
  page,
}) => {
  await recordHistory(page);
  await open(page, "slow-authors");
  const title = reader(page).getByRole("heading", { level: 1 });
  const soon = { timeout: 1_500 };
  await openArticle(page, garden);
  await openArticle(page, water);
  await expect(title).toHaveText(water, soon);
  // Every press lands before the open article's authors arrive.
  await control(page, "button", "back").click();
  await expect(title).toHaveText(garden, soon);
  await control(page, "button", "forward").click();
  await expect(title).toHaveText(water, soon);
  await expect(reader(page).locator(".xaga-reader-byline")).toContainText(
    "By Jane Doe"
  );
});
