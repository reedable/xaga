import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  selectFilter,
  shareAction,
  openArticle,
  startCapture,
  test,
  testStart,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

const unreadCount = (page: Page) =>
  page
    .getByRole("listitem")
    .filter({ has: control(page, "button", "all-items") })
    .locator("[data-collection-count]");

const item = (page: Page, id: string) => control(page, "menuitem", id);

/** No article was opened: the reading pane has nothing to share. */
const expectNothingOpened = (page: Page) =>
  expect(page.getByTestId("entry-reader")).toHaveCount(0);

test("changes an article's read status without opening it", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "unread");
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "2");
  const article = articleButton(page, garden);

  await article.click({ button: "right" });
  const markRead = await item(page, "article-toggle-read").textContent();
  await item(page, "article-toggle-read").click();
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "1");
  // Unread no longer lists the article, and the next one takes its place.
  await expect(article).toHaveCount(0);
  await expect(articleButton(page, water)).toBeFocused();
  await expectNothingOpened(page);

  // All still lists it.
  await selectFilter(page, "all");
  await article.click({ button: "right" });
  await expect(item(page, "article-toggle-read")).not.toHaveText(markRead!);
  await item(page, "article-toggle-read").click();
  await expect(article).toBeFocused();
  await page.keyboard.press("Shift+F10");
  await expect(item(page, "article-toggle-read")).toHaveText(markRead!);
  await item(page, "article-toggle-read").click();
  await expect(article).toBeFocused();
  await expectNothingOpened(page);
});

test("marks the chosen article and those above it, and nothing below", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "unread");

  // The first article has none above it, so only it changes.
  await articleButton(page, garden).click({ button: "right" });
  await item(page, "article-mark-through-read").click();
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "1");
  await expect(articleButton(page, garden)).toHaveCount(0);
  await expect(articleButton(page, water)).toBeVisible();
  await selectFilter(page, "all");
  await articleButton(page, garden).click({ button: "right" });
  await item(page, "article-toggle-read").click();
  await selectFilter(page, "unread");
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "2");
  await articleButton(page, water).focus();
  await page.keyboard.press("ContextMenu");
  await item(page, "article-mark-through-read").click();
  await expect(unreadCount(page)).toHaveCount(0);
  await expect(articleButton(page, garden)).toHaveCount(0);
  await expect(articleButton(page, water)).toHaveCount(0);
  // The row that opened the menu is gone, so the header takes focus.
  await expect(page.locator(":focus")).toHaveCount(1);
  await expectNothingOpened(page);
});

test("shows that an article is read before it leaves, and keeps one marked unread again", async ({
  page,
}) => {
  await page.clock.install({ time: testStart });
  await startCapture(page);
  await selectFilter(page, "unread");
  const article = articleButton(page, garden);
  await expect(article).toBeVisible();
  // Rows leave only when the test moves the clock.
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1000));
  const toggle = async () => {
    await article.click({ button: "right" });
    await item(page, "article-toggle-read").click();
    // The menu fades out.
    await page.clock.runFor(400);
    await expect(page.getByRole("menu")).toHaveCount(0);
  };
  await toggle();
  await expect(article).toBeVisible();
  await toggle();
  await page.clock.runFor(2000);
  await expect(article).toBeVisible();

  await toggle();
  await expect(article).toBeVisible();
  await page.clock.runFor(2000);
  await expect(article).toHaveCount(0);
});

test("outlines only the row that an open menu acts on", async ({ page }) => {
  await startCapture(page);
  for (const row of [
    articleButton(page, water),
    control(page, "button", "all-items"),
    control(page, "button", "trash"),
  ]) {
    await expect(row).toHaveCSS("outline-style", "none");
    const text = (await row.textContent())!;
    await row.click({ button: "right" });
    // The menu hides the page from roles while it is open.
    const outlined = page.locator("[data-menu-open]");
    await expect(outlined).toHaveText(text);
    await expect(outlined).toHaveCSS("outline-style", "solid");
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-menu-open]")).toHaveCount(0);
  }
});

test("keeps the user's place when many rows above leave", async ({ page }) => {
  // This fixture has 48 articles.
  await page.goto("/?scenario=startup-view-scrolled");
  await waitForCaptureReady(page);
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
  await selectFilter(page, "unread");
  await control(page, "button", "all-items").click();
  const marked = articleButton(page, "Viewport row 30");
  const scroller = page.getByTestId("entity-list-scroller");
  await expect(async () => {
    await scroller.evaluate((node) => node.scrollBy({ top: 200 }));
    await expect(marked).toBeInViewport({ timeout: 100 });
  }).toPass();
  await marked.click({ button: "right" });
  await item(page, "article-mark-through-read").click();
  await expect(marked).toHaveCount(0);
  const next = articleButton(page, "Viewport row 31");
  await expect(next).toBeInViewport();
  await expect(next).toBeFocused();
});

test("reports an article that could not be marked", async ({ page }) => {
  await startCapture(page, "light", "mark-read-failure");
  await selectFilter(page, "unread");
  await articleButton(page, water).click({ button: "right" });
  await item(page, "article-mark-through-read").click();
  await expect(page.getByRole("alert")).toHaveCount(1);
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "1");
  // Only the article that was saved leaves.
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toHaveCount(0);
});

test("adds an article to Favorites and removes it", async ({ page }) => {
  await startCapture(page);
  const article = articleButton(page, water);
  const favorite = control(page, "list", "sidebar-favorites-list").getByRole(
    "button",
    { name: water, exact: true }
  );
  await expect(favorite).toHaveCount(0);
  for (const [location, count] of [
    ["root", 1],
    ["none", 0],
  ] as const) {
    await article.click({ button: "right" });
    await item(page, "article-favorite").click();
    await page.getByTestId("favorite-location").selectOption(location);
    await control(page, "button", "save-favorite").click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(article).toBeFocused();
    await expect(favorite).toHaveCount(count);
  }
  await expectNothingOpened(page);
});

test("annotations and articles in Trash have no context menu", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await page
    .getByTestId("entity-list-scroller")
    .getByRole("button", { name: /Begin with one question/ })
    .click({ button: "right" });
  await expect(page.getByRole("menu")).toHaveCount(0);

  await openArticle(page, garden);
  await shareAction(page, "move-article-to-trash");
  await expect(page.getByTestId("article-in-trash").first()).toBeVisible();
  await articleButton(page, garden).click({ button: "right" });
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("a read-only library disables every item", async ({ page }) => {
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await articleButton(page, garden).click({ button: "right" });
  const items = page.getByRole("menuitem");
  await expect(items).toHaveCount(3);
  for (const entry of await items.all()) await expect(entry).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(articleButton(page, garden)).toBeFocused();
});

test("indexing off leaves out Favorites", async ({ page, context }) => {
  await startCapture(page);
  const settings = await context.newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await settings.locator('input[name="document-indexing"]').uncheck();
  await expect(page.getByTestId("sidebar-topics-toggle")).toHaveCount(0);
  await articleButton(page, garden).click({ button: "right" });
  await expect(page.getByRole("menuitem")).toHaveCount(2);
  await expect(item(page, "article-favorite")).toHaveCount(0);
});

test("a date heading marks only what is above it, and the first has no menu", async ({
  page,
  context,
}) => {
  await page.clock.install({ time: new Date("2026-12-24T12:00:00Z") });
  const settings = await context.newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();
  await settings.evaluate(
    (visits) =>
      localStorage.setItem("capture-history-visits", JSON.stringify(visits)),
    [
      { entryId: "garden", visitedAt: "2026-12-24T09:00:00.000Z" },
      { entryId: "water", visitedAt: "2026-12-23T09:00:00.000Z" },
      { entryId: "wood", visitedAt: "2026-12-22T09:00:00.000Z" },
    ]
  );
  await settings.close();
  await startCapture(page);
  await selectFilter(page, "unread");
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "2");
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-history-toggle").click();
  await control(page, "button", "history:lastSevenDays").click();
  const headings = page
    .getByTestId("entity-list-scroller")
    .getByRole("heading", { level: 3 });
  await expect(headings).toHaveCount(3);
  const markAbove = item(page, "date-group-mark-above-read");
  const readLabel = async (title: string) => {
    await articleButton(page, title).click({ button: "right" });
    const toggle = item(page, "article-toggle-read");
    const label = await toggle.textContent();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    return label;
  };
  const unreadLabel = await readLabel(garden);
  expect(await readLabel(water)).toBe(unreadLabel);

  await headings.nth(0).click({ button: "right" });
  await expect(page.getByRole("menu")).toHaveCount(0);

  await headings.nth(1).click({ button: "right" });
  await markAbove.click();
  await expect.poll(() => readLabel(garden)).not.toBe(unreadLabel);
  expect(await readLabel(water)).toBe(unreadLabel);

  // Everything above it is read, so there is nothing left to mark.
  await headings.nth(1).click({ button: "right" });
  await expect(markAbove).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(headings.nth(1)).toBeFocused();

  await headings.nth(2).click({ button: "right" });
  await markAbove.click();
  await expect.poll(() => readLabel(water)).not.toBe(unreadLabel);
  await expectNothingOpened(page);
});
