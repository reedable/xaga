import type { Locator, Page } from "@playwright/test";
import {
  articleButton,
  expect,
  openArticle,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

/** The height of the row and the place of each word of its title, at every width
 *  that the List View takes from 320 to 480 pixels. The sweep crosses the widths
 *  where a wider title would need another line, whatever font is installed. */
function measureRow(row: Locator) {
  return row.evaluate((node) => {
    const list = node.closest<HTMLElement>(
      "[data-testid='entity-list-scroller']"
    )!;
    const title = node.querySelector(".MuiListItemText-primary")!;
    const words: Range[] = [];
    const texts = document.createTreeWalker(title, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const text = texts.currentNode as Text;
      if (text.parentElement!.closest("[class*='ScreenReaderOnly']")) continue;
      for (const match of text.data.matchAll(/\S+/g)) {
        const range = document.createRange();
        range.setStart(text, match.index);
        range.setEnd(text, match.index + match[0].length);
        words.push(range);
      }
    }
    const previous = list.style.width;
    const measured = [];
    for (let width = 320; width <= 480; width += 2) {
      list.style.width = `${width}px`;
      const box = node.getBoundingClientRect();
      measured.push({
        width,
        height: box.height,
        words: words.map((word) => {
          const { x, y } = word.getBoundingClientRect();
          return [Math.round(x - box.x), Math.round(y - box.y)];
        }),
      });
    }
    list.style.width = previous;
    return measured;
  });
}

type Measured = Awaited<ReturnType<typeof measureRow>>;

/** The widths at which the row's height or a word of its title differs. */
function findMoves(before: Measured, after: Measured) {
  return before
    .filter((row, i) => JSON.stringify(row) !== JSON.stringify(after[i]))
    .map(({ width }) => width);
}

/** Give the row a title long enough to wrap. */
async function lengthenTitle(row: Locator, title: string, longer: string) {
  await row.evaluate(
    (node, { title, longer }) => {
      const texts = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
      while (texts.nextNode()) {
        const text = texts.currentNode as Text;
        if (text.data === title) text.data = longer;
      }
    },
    { title, longer }
  );
  await expect(row).toContainText(longer);
}

const lengths = {
  "two-line": `${garden} – Interesting Engineering`,
  clamped: `${garden} – ${"Interesting engineering stories of the year ".repeat(4).trim()}`,
};

for (const [name, longer] of Object.entries(lengths)) {
  test(`selecting an article moves nothing in its row with a ${name} title`, async ({
    page,
  }) => {
    await startCapture(page);
    const row = articleButton(page, garden);
    await lengthenTitle(row, garden, longer);
    await expect(row).not.toHaveClass(/Mui-selected/);
    const before = await measureRow(row);
    await row.click();
    await expect(row).toHaveClass(/Mui-selected/);
    await expect(row).toContainText(longer);
    expect(findMoves(before, await measureRow(row))).toEqual([]);

    await articleButton(page, water).click();
    await expect(row).not.toHaveClass(/Mui-selected/);
    expect(findMoves(before, await measureRow(row))).toEqual([]);
  });
}

/** How much of the title is painted, as the sum of each pixel's distance from the
 *  background. Hiding the row's fill leaves the title as the only difference. */
async function measureInk(page: Page, row: Locator) {
  await page.mouse.move(0, 400);
  const title = row.locator(".MuiListItemText-primary");
  await row.evaluate((node) => {
    node.style.setProperty("background-color", "transparent", "important");
    node.style.setProperty("transition", "none");
  });
  const image = (await title.screenshot()).toString("base64");
  return page.evaluate(async (image) => {
    const bytes = Uint8Array.from(atob(image), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes]));
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = canvas.getContext("2d")!;
    context.drawImage(bitmap, 0, 0);
    const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) ink += Math.abs(data[i] - data[0]);
    return ink;
  }, image);
}

for (const theme of ["light", "dark"] as const) {
  test(`a selected article's title is heavier in ${theme}`, async ({
    page,
  }) => {
    // The weight comes from the macOS system font.
    test.skip(process.platform !== "darwin", "Needs the macOS system font");
    await startCapture(page, theme);
    const row = articleButton(page, garden);
    // Opening the article marks it as read, which must not count as a difference.
    await openArticle(page, garden);
    await openArticle(page, water);
    await expect(row).not.toHaveClass(/Mui-selected/);
    const plain = await measureInk(page, row);
    await openArticle(page, garden);
    await expect(row).toHaveClass(/Mui-selected/);
    expect(await measureInk(page, row)).toBeGreaterThan(plain * 1.1);
  });
}
