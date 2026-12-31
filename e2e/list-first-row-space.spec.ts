import type { Locator, Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  openArticle,
  selectFilter,
  shareAction,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";

/** 0.5rem, the space between a row's fill and the sides of the list. */
const space = 8;

const liveList = (page: Page) => page.getByTestId("entity-list-scroller");
const restoredList = (page: Page) => page.getByTestId("restored-list-scroller");
const rows = (list: Locator) => list.locator(".MuiListItemButton-root");
const headings = (list: Locator) => list.getByRole("heading", { level: 3 });

/** How far the row's fill starts below the ListView header. */
async function spaceAbove(page: Page, row: Locator) {
  const header = (await page.getByTestId("entity-list-header").boundingBox())!;
  const box = (await row.boundingBox())!;
  return Math.round(box.y - (header.y + header.height));
}

async function openTopic(page: Page) {
  await startCapture(page, "dark", "topic-matches");
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  await expect(control(page, "button", "topic-sort")).toBeVisible();
  await expect(headings(liveList(page))).toHaveCount(0);
  await expect(rows(liveList(page)).nth(1)).toBeVisible();
}

test("a Topic sorted by relevance has space above its first row, selected or not", async ({
  page,
}) => {
  await openTopic(page);
  const first = rows(liveList(page)).first();
  await expect(first).not.toHaveClass(/Mui-selected/);
  await expect.poll(() => spaceAbove(page, first)).toBe(space);
  await first.click();
  await expect(first).toHaveClass(/Mui-selected/);
  await expect.poll(() => spaceAbove(page, first)).toBe(space);
});

test("Trash has space above its first row", async ({ page }) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await shareAction(page, "move-article-to-trash");
  await control(page, "button", "trash").click();
  const row = articleButton(page, garden);
  await expect(row.getByTestId("article-in-trash")).toBeVisible();
  await expect(headings(liveList(page))).toHaveCount(0);
  await expect.poll(() => spaceAbove(page, row)).toBe(space);
});

test("a restored list has the same space", async ({ page }) => {
  await page.goto("/?scenario=startup-view-match");
  const restored = rows(restoredList(page)).first();
  await expect(restored).toHaveClass(/Mui-selected/);
  await expect(headings(restoredList(page))).toHaveCount(0);
  await expect.poll(() => spaceAbove(page, restored)).toBe(space);
});

test("the space scrolls away with the rows and returns with Up to the first row", async ({
  page,
}) => {
  await openTopic(page);
  await page.addStyleTag({
    content:
      '[data-testid="entity-list-scroller"] { flex: none !important; height: 100px !important; }',
  });
  const list = liveList(page);
  const first = rows(list).first();
  await rows(list).nth(1).click();
  await expect(rows(list).nth(1)).toHaveClass(/Mui-selected/);
  await list.evaluate((node) => {
    node.scrollTop = 40;
  });
  await expect.poll(() => spaceAbove(page, first)).toBe(space - 40);
  // The rows scroll up to the header: the space is not a band above the list.
  expect(await spaceAbove(page, list)).toBe(0);

  await page.keyboard.press("ArrowUp");
  await expect(first).toBeFocused();
  await expect(first).toHaveClass(/Mui-selected/);
  await expect.poll(() => spaceAbove(page, first)).toBe(space);
});

test("a list with date headings has no space above its first heading or row", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  const heading = headings(liveList(page)).first();
  await expect(heading).toBeVisible();
  const first = rows(liveList(page)).first();
  await first.click();
  await expect(first).toHaveClass(/Mui-selected/);
  await expect.poll(() => spaceAbove(page, heading)).toBe(0);
  const box = (await heading.boundingBox())!;
  expect(await spaceAbove(page, first)).toBe(Math.round(box.height));
});
