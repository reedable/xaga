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
const water = "Following the water";
const short = "2 days ago • a.example";
const long = "24 minutes ago • interestingengineering.com";
const longer = `24 minutes ago • ${"interesting".repeat(6)}.com`;

/** Shows `text` as the row's date and site. The fixtures' own sites are short. */
async function setByline(row: Locator, text: string) {
  await row.evaluate((row, text) => {
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
    while (walker.nextNode())
      if (walker.currentNode.nodeValue!.includes(" • ")) {
        walker.currentNode.nodeValue = text;
        return;
      }
    throw new Error("The row has no date and site");
  }, text);
}

/** How the row shows its date and site. */
function byline(row: Locator) {
  return row.evaluate((row) => {
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
    while (walker.nextNode())
      if (walker.currentNode.nodeValue!.includes(" • ")) break;
    const text = walker.currentNode;
    const range = document.createRange();
    range.selectNodeContents(text);
    const tops = [...range.getClientRects()].map(({ top }) => Math.round(top));
    let ellipsis = false;
    for (
      let element = text.parentElement!;
      element !== row;
      element = element.parentElement!
    )
      if (
        getComputedStyle(element).textOverflow === "ellipsis" &&
        getComputedStyle(element).overflowX !== "visible" &&
        element.scrollWidth > element.clientWidth
      )
        ellipsis = true;
    return { lines: new Set(tops).size, ellipsis };
  });
}

const height = async (row: Locator) => (await row.boundingBox())!.height;

async function expectOneLine(row: Locator, text: string) {
  await setByline(row, short);
  const before = await height(row);
  await setByline(row, text);
  expect(await byline(row)).toEqual({ lines: 1, ellipsis: true });
  expect(await height(row)).toBe(before);
}

async function openList(page: Page) {
  await startCapture(page);
  await selectFilter(page, "all");
  return articleButton(page, garden);
}

for (const [name, text] of [
  ["a long date and site", long],
  ["a site wider than the list", longer],
])
  test(`${name} stays on one line with an ellipsis`, async ({ page }) => {
    await expectOneLine(await openList(page), text);
  });

test("the restored list keeps a long date and site on one line", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-match");
  const list = page.getByTestId("restored-list-scroller");
  await expect(list).toBeVisible();
  await expectOneLine(
    list.getByRole("button", { name: new RegExp(garden) }),
    long
  );
});

test("a long date and site leaves In Trash whole", async ({ page }) => {
  const row = await openList(page);
  await openArticle(page, garden);
  await shareAction(page, "move-article-to-trash");
  await control(page, "button", "trash").click();
  const label = row.getByTestId("article-in-trash");
  await expect(label).toBeVisible();
  await expectOneLine(row, long);
  const inside = await label.evaluate((label) => {
    const row = label.closest('[role="button"], button')!;
    const style = getComputedStyle(row);
    const end =
      row.getBoundingClientRect().right - parseFloat(style.paddingRight);
    return (
      label.scrollWidth <= label.clientWidth + 1 &&
      label.getBoundingClientRect().right <= end + 0.5
    );
  });
  expect(inside).toBe(true);
});

test("a date and site that fits is shown whole", async ({ page }) => {
  await openList(page);
  for (const title of [garden, water])
    expect(await byline(articleButton(page, title))).toEqual({
      lines: 1,
      ellipsis: false,
    });
});

test("the row's accessible name has the whole date and site", async ({
  page,
}) => {
  const row = await openList(page);
  await setByline(row, longer);
  await expect(row).toHaveAccessibleName(new RegExp(longer));
});

test("a long title still wraps", async ({ page }) => {
  const row = await openList(page);
  const before = await height(row);
  await row.getByText(garden, { exact: true }).evaluate((element, title) => {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    while (walker.nextNode())
      if (walker.currentNode.nodeValue === title)
        walker.currentNode.nodeValue = `${title} `.repeat(4);
  }, garden);
  expect(await height(row)).toBeGreaterThan(before);
});
