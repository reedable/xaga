import {
  articleButton,
  control,
  expect,
  expectFilter,
  openArticle,
  reader,
  selectFilter,
  selectFilterFromMenu,
  setSidebarVisible,
  shareAction,
  startCapture,
  test,
  waitForCaptureReady,
  libraryFilter,
} from "./fixtures";
import type { Locator, Page } from "@playwright/test";

const additionalFeedUrl = "https://workshop.example/feed.xml";
const garden = "A garden for every season";
const water = "Following the water";
const workshop = "Making room for a workshop";

const listRows = (page: Page) =>
  page.getByTestId("entity-list-scroller").getByRole("button");

/** The row that holds a collection's button, count and actions. */
const rowOf = (collection: Locator) =>
  collection.locator('xpath=ancestor::*[@role="listitem" or self::li][1]');

/** A collection's count equals the number of items that opening it lists. */
async function expectCountToMatchList(page: Page, collection: Locator) {
  const count = rowOf(collection).locator("[data-collection-count]");
  await expect(count).toBeVisible();
  const expected = Number(await count.getAttribute("data-collection-count"));
  await collection.click();
  await expect(listRows(page)).toHaveCount(expected);
}

test("one keyboard-accessible choice filters, counts and orders collections and items", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  const trigger = control(page, "button", "sidebar-filter-trigger");
  const refresh = control(page, "button", "refresh").first();
  const triggerBox = (await trigger.boundingBox())!;
  const refreshBox = (await refresh.boundingBox())!;
  expect(triggerBox.y).toBe(refreshBox.y);
  expect(triggerBox.height).toBe(refreshBox.height);
  const backBox = (await control(page, "button", "back").boundingBox())!;
  const forwardBox = (await control(page, "button", "forward").boundingBox())!;
  expect(refreshBox.x - (triggerBox.x + triggerBox.width)).toBe(
    forwardBox.x - (backBox.x + backBox.width)
  );
  await trigger.hover();
  await expect(page.getByRole("tooltip")).toBeVisible();

  await control(page, "button", "add-feed").click();
  const dialog = page.getByRole("dialog").filter({ hasText: "Add Feed" });
  await control(dialog, "textbox", "feed-url").fill(additionalFeedUrl);
  await control(dialog, "textbox", "collection-name").fill("A workshop");
  await control(dialog, "button", "add").click();
  await expect(dialog).not.toBeVisible();
  await control(page, "button", "all-items").click();
  await control(page, "button", "sidebar-feeds-toggle").click();
  const feeds = control(page, "list", "sidebar-feeds-list")
    .getByRole("button")
    .filter({ hasText: /^(Field notes|A workshop)$/ });

  // All is the default: every item, every collection by name with its article
  // count, and All items with the library's article count.
  await expectFilter(page, "all");
  await expect(feeds).toHaveText(["A workshop", "Field notes"]);
  for (const feed of await feeds.all())
    await expect(rowOf(feed).locator("[data-collection-count]")).toHaveCount(1);
  await expect(
    rowOf(control(page, "button", "all-items")).locator(
      "[data-collection-count]"
    )
  ).toHaveCount(1);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, workshop)).toBeVisible();

  await trigger.focus();
  await page.keyboard.press("Enter");
  await expect(libraryFilter(page)).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(control(page, "radio", "filter-all")).toBeFocused();
  await testInfo.attach("sidebar-filter-panel", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  // The arrow keys move the choice, which applies at once.
  await page.keyboard.press("ArrowUp");
  await expectFilter(page, "saved");
  await page.keyboard.press("ArrowUp");
  await expectFilter(page, "unread");
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();

  await expect(feeds).toHaveText(["Field notes"]);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, workshop)).toHaveCount(0);
  await expectCountToMatchList(page, control(page, "button", "all-items"));
  await expectCountToMatchList(page, feeds.filter({ hasText: "Field notes" }));

  await selectFilter(page, "saved");
  await control(page, "button", "all-items").click();
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, workshop)).toBeVisible();
  await expect(articleButton(page, water)).toHaveCount(0);
  await expectCountToMatchList(page, control(page, "button", "all-items"));

  // Moving between collections and reading never change the choice.
  await openArticle(page, garden);
  await expectFilter(page, "saved");
});

test("the View menu and the panel always show the same choice", async ({
  page,
}) => {
  await startCapture(page);
  const trigger = control(page, "button", "sidebar-filter-trigger");
  for (const filter of ["unread", "saved", "all"] as const) {
    await selectFilterFromMenu(page, filter);
    await trigger.click();
    await expect(control(page, "radio", `filter-${filter}`)).toBeChecked();
    await page.keyboard.press("Escape");
  }
  for (const filter of ["unread", "saved", "all"] as const) {
    await selectFilter(page, filter);
    await expectFilter(page, filter);
  }
});

test("the View menu filters the list while the Sidebar is hidden", async ({
  page,
}) => {
  await startCapture(page);
  await setSidebarVisible(page, false);
  await expect(
    control(page, "button", "sidebar-filter-trigger")
  ).not.toBeVisible();
  await expect(articleButton(page, workshop)).toBeVisible();
  await selectFilterFromMenu(page, "unread");
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, workshop)).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(
    rowOf(control(page, "button", "all-items")).locator(
      "[data-collection-count]"
    )
  ).toHaveAttribute("data-collection-count", "2");
});

test("Tags count, order and hide by the current filter", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  await control(page, "button", "sidebar-tags-toggle").click();
  const tags = control(page, "button", "tag-row");
  await expect(tags).toHaveText(["Outdoors", "Projects"]);

  await selectFilter(page, "saved");
  // Projects has a saved article and a saved annotation.
  await expect(tags).toHaveText(["Projects", "Outdoors"]);
  await testInfo.attach("tag-counts", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await expectCountToMatchList(page, tags.filter({ hasText: "Projects" }));
  await expectCountToMatchList(page, tags.filter({ hasText: "Outdoors" }));

  await selectFilter(page, "unread");
  await expect(tags).toHaveText(["Outdoors"]);
  await expectCountToMatchList(page, tags.filter({ hasText: "Outdoors" }));
  // The open Tag stays open, and leaves the Sidebar, when it stops matching.
  await openArticle(page, garden);
  await expect(tags).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();
});

test("History counts and filters every period and keeps its visit order", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();

  await openArticle(page, workshop);
  await openArticle(page, garden);
  await openArticle(page, water);
  await control(page, "button", "sidebar-history-toggle").click();
  const today = control(page, "button", "history:today");
  await expect(today).toBeVisible();

  // Everything visited was read by opening it.
  await selectFilter(page, "unread");
  await expect(today).toHaveCount(0);
  await shareAction(page, "toggle-read");
  await expect(today).toBeVisible();
  await testInfo.attach("history-counts", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await expectCountToMatchList(page, today);
  await expect(articleButton(page, water)).toBeVisible();

  // Reading from an Unread list keeps the article there until the list reloads.
  await articleButton(page, water).click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    water
  );
  await expect(today).toHaveCount(0);
  await expect(articleButton(page, water)).toBeVisible();

  await selectFilter(page, "saved");
  await expect(listRows(page)).toHaveCount(2);
  await expect(listRows(page).first()).toHaveAccessibleName(
    new RegExp(`^${garden} `)
  );
  await expectCountToMatchList(page, today);
});

test("a restored filter applies to the Sidebar and the list", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-unread");
  await expectFilter(page, "unread");
  // The panel was saved open, and restoring it leaves focus alone.
  const filter = libraryFilter(page);
  await expect(filter).toBeVisible();
  await expect(filter).not.toBeFocused();
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
  const allItems = control(page, "button", "all-items");
  await expect(
    rowOf(allItems).locator("[data-collection-count]")
  ).toHaveAttribute("data-collection-count", "2");
  await allItems.click();
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, workshop)).toHaveCount(0);
});
