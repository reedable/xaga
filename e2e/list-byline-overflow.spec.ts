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
const short = { date: "2 days ago", site: "a.example" };
const long = { date: "24 minutes ago", site: "interestingengineering.com" };
const longer = { ...long, site: `${"interesting".repeat(6)}.com` };

type Text = typeof short;

/** Shows `text` as the row's date and site. The fixtures' own sites are short. */
async function setByline(row: Locator, text: Text) {
  await row.evaluate((row, { date, site }) => {
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
    while (walker.nextNode())
      if (walker.currentNode.nodeValue === " • ") {
        const separator = walker.currentNode.parentElement!;
        separator.previousElementSibling!.firstChild!.nodeValue = date;
        separator.nextElementSibling!.firstChild!.nodeValue = site;
        return;
      }
    throw new Error("The row has no date and site");
  }, text);
}

/** How the row shows its date and site. */
function byline(row: Locator) {
  return row.evaluate((row) => {
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) if (walker.currentNode.nodeValue === " • ") break;
    const byline = walker.currentNode.parentElement!.parentElement!;
    // Measure the text alone: the box around it can start higher.
    const range = document.createRange();
    const tops = [...byline.children]
      .flatMap((element) => {
        range.selectNodeContents(element);
        return [...range.getClientRects()];
      })
      .filter(({ width }) => width > 0)
      .map(({ top }) => Math.round(top));
    const ellipsis = [byline, ...byline.children].some(
      (element) =>
        getComputedStyle(element).textOverflow === "ellipsis" &&
        getComputedStyle(element).overflowX !== "visible" &&
        element.scrollWidth > element.clientWidth
    );
    return { lines: new Set(tops).size, ellipsis };
  });
}

const height = async (row: Locator) => (await row.boundingBox())!.height;

/** The list starts at 20rem, where the site goes below the date. */
async function setListWidth(page: Page, width: string) {
  await page
    .locator("#entity-list-column")
    .evaluate(
      (column, width) => column.style.setProperty("--list-width", width),
      width
    );
}

async function expectLines(
  row: Locator,
  text: Text,
  expected: { lines: number; ellipsis: boolean }
) {
  await setByline(row, short);
  const before = await height(row);
  await setByline(row, text);
  expect(await byline(row)).toEqual(expected);
  expect(await height(row)).toBe(before);
}

async function openList(page: Page) {
  await startCapture(page);
  await selectFilter(page, "all");
  return articleButton(page, garden);
}

test("a narrow list puts the site on a line below the date", async ({
  page,
}) => {
  const row = await openList(page);
  await expectLines(row, long, { lines: 2, ellipsis: false });
  await expectLines(row, longer, { lines: 2, ellipsis: true });
});

test("a wider list keeps the date and site on one line", async ({ page }) => {
  const row = await openList(page);
  await setListWidth(page, "20.125rem");
  await expectLines(row, short, { lines: 1, ellipsis: false });
  await expectLines(row, longer, { lines: 1, ellipsis: true });
});

for (const width of ["20rem", "24rem"])
  test(`the unread dot is level with the date at ${width}`, async ({
    page,
  }) => {
    const row = await openList(page);
    await setListWidth(page, width);
    const center = async (locator: Locator) => {
      const box = (await locator.boundingBox())!;
      return box.y + box.height / 2;
    };
    const dot = await center(row.getByTestId("unread-icon"));
    const date = await center(row.getByText(/^Jan 15, /));
    expect(Math.abs(dot - date)).toBeLessThan(1);
  });

test("the restored list puts the site on a line below the date", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-match");
  const list = page.getByTestId("restored-list-scroller");
  await expect(list).toBeVisible();
  const row = list.getByRole("button", { name: new RegExp(garden) });
  await expectLines(row, long, { lines: 2, ellipsis: false });
  await setListWidth(page, "20.125rem");
  await expectLines(row, longer, { lines: 1, ellipsis: true });
});

test("a long date and site leaves In Trash whole", async ({ page }) => {
  const row = await openList(page);
  await openArticle(page, garden);
  await shareAction(page, "move-article-to-trash");
  await control(page, "button", "trash").click();
  const label = row.getByTestId("article-in-trash");
  await expect(label).toBeVisible();
  await expectLines(row, longer, { lines: 2, ellipsis: true });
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
      lines: 2,
      ellipsis: false,
    });
});

test("the row's accessible name has the whole date and site", async ({
  page,
}) => {
  const row = await openList(page);
  await setByline(row, longer);
  await expect(row).toHaveAccessibleName(
    new RegExp(`${longer.date} ${longer.site}`)
  );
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
