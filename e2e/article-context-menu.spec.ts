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
  await expect(article).toBeFocused();
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "1");
  // The article stays in the open list.
  await expect(article).toBeVisible();

  await page.keyboard.press("Shift+F10");
  await expect(item(page, "article-toggle-read")).not.toHaveText(markRead!);
  await item(page, "article-toggle-read").click();
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "2");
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
  await articleButton(page, garden).click({ button: "right" });
  await expect(item(page, "article-mark-through-read")).toBeDisabled();
  await item(page, "article-toggle-read").click();
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "2");

  await articleButton(page, water).focus();
  await page.keyboard.press("ContextMenu");
  await item(page, "article-mark-through-read").click();
  await expect(unreadCount(page)).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toBeVisible();
  await expectNothingOpened(page);
});

test("reports an article that could not be marked", async ({ page }) => {
  await startCapture(page, "light", "mark-read-failure");
  await selectFilter(page, "unread");
  await articleButton(page, water).click({ button: "right" });
  await item(page, "article-mark-through-read").click();
  await expect(page.getByRole("alert")).toHaveCount(1);
  await expect(unreadCount(page)).toHaveAttribute("data-collection-count", "1");
});

test("adds an article to Favorites and removes it", async ({ page }) => {
  await startCapture(page);
  const article = articleButton(page, water);
  const favorite = control(page, "list", "sidebar-shortcuts-list").getByRole(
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
    await page.getByTestId("shortcut-location").selectOption(location);
    await control(page, "button", "save-shortcut").click();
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
