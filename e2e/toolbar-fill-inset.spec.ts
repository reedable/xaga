import type { Locator, Page } from "@playwright/test";
import { control, expect, openArticle, startCapture, test } from "./fixtures";

const garden = "A garden for every season";

/** A picture of the button's box alone. */
async function shoot(page: Page, button: Locator) {
  const clip = (await button.boundingBox())!;
  return (await page.screenshot({ clip })).toString("base64");
}

/** How far a button's fill is painted from each edge of its box, in pixels.
 *  `plain` shows the capsule without the fill: the same button before it filled,
 *  or an unfilled button in the same row. */
function fillInset(page: Page, filled: string, plain: string) {
  return page.evaluate(
    async ({ filled, plain }) => {
      const read = async (image: string) => {
        const bytes = Uint8Array.from(atob(image), (c) => c.charCodeAt(0));
        const bitmap = await createImageBitmap(new Blob([bytes]));
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
        const context = canvas.getContext("2d")!;
        context.drawImage(bitmap, 0, 0);
        const pixel = (x: number, y: number) =>
          context.getImageData(x, y, 1, 1).data;
        return { pixel, size: bitmap.width };
      };
      const [a, b] = [await read(filled), await read(plain)];
      const last = a.size - 1;
      const middle = Math.round(a.size / 2);
      const firstFilled = (at: (step: number) => [number, number]) => {
        // The capsule's outline, antialiased at its round ends, covers two pixels.
        for (let step = 2; step < middle; step++) {
          const [x, y] = at(step);
          const [p, q] = [a.pixel(x, y), b.pixel(x, y)];
          if ([0, 1, 2].some((i) => Math.abs(p[i] - q[i]) > 3)) return step;
        }
        return null;
      };
      return {
        top: firstFilled((step) => [middle, step]),
        bottom: firstFilled((step) => [middle, last - step]),
        left: firstFilled((step) => [step, middle]),
        right: firstFilled((step) => [last - step, middle]),
      };
    },
    { filled, plain }
  );
}

const inset = { top: 4, bottom: 4, left: 4, right: 4 };

async function bookmarkArticle(
  page: Page,
  color: string,
  theme: "light" | "dark" = "light"
) {
  await startCapture(page, theme);
  await openArticle(page, garden);
  const toggle = control(page, "button", "bookmark-toggle");
  await toggle.click();
  const palette = control(page, "dialog", "bookmark-palette");
  await control(palette, "button", color).click();
  await expect(toggle).toHaveAttribute("data-bookmark-color", color);
  if (await palette.isVisible()) await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  return toggle;
}

for (const theme of ["light", "dark"] as const) {
  for (const width of [1440, 900]) {
    test(`a bookmark's fill stays clear of the capsule's edge in ${theme} at width ${width}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      const toggle = await bookmarkArticle(page, "red", theme);
      const share = control(page, "button", "share");
      await page.mouse.move(0, 400);
      expect(
        await fillInset(
          page,
          await shoot(page, toggle),
          await shoot(page, share)
        )
      ).toEqual(inset);
      await toggle.hover();
      expect(
        await fillInset(
          page,
          await shoot(page, toggle),
          await shoot(page, share)
        )
      ).toEqual(inset);
    });
  }

  test(`the Sidebar button's fill stays clear of the capsule's edge in ${theme}`, async ({
    page,
  }) => {
    await startCapture(page, theme);
    const toggle = control(page, "button", "sidebar-toggle");
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
    await page.mouse.move(0, 400);
    expect(
      await fillInset(
        page,
        await shoot(page, toggle),
        await shoot(page, control(page, "button", "refresh").first())
      )
    ).toEqual(inset);
  });
}

test("a bookmarked button takes clicks across its whole box", async ({
  page,
}) => {
  const toggle = await bookmarkArticle(page, "red");
  const result = await toggle.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    return {
      width: box.width,
      height: box.height,
      hits: [
        [middle.x, box.top + 1],
        [middle.x, box.bottom - 2],
        [box.left + 1, middle.y],
        [box.right - 2, middle.y],
      ].map(([x, y]) => element.contains(document.elementFromPoint(x, y))),
    };
  });
  expect(result).toEqual({
    width: 36,
    height: 36,
    hits: [true, true, true, true],
  });
});

for (const theme of ["light", "dark"] as const) {
  for (const width of [1440, 900]) {
    test(`the fill under the pointer stays clear of the capsule's edge in ${theme} at width ${width}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await startCapture(page, theme);
      // A topic's list has buttons of its own, and a second article enables Back.
      await control(page, "button", "sidebar-topics-toggle").click();
      await control(page, "list", "sidebar-topics-list")
        .getByRole("button", { name: "Everyday discoveries", exact: true })
        .click();
      await expect(control(page, "button", "edit-collection")).toBeVisible();
      await openArticle(page, garden);
      const buttons = page.locator(
        "[class*='Capsule'] button.MuiIconButton-root:enabled:not([data-selected]):visible"
      );
      const names: string[] = [];
      for (const button of await buttons.all()) {
        const name = (await button.getAttribute("data-testid")) ?? "";
        names.push(name);
        await page.mouse.move(0, 400);
        const plain = await shoot(page, button);
        await button.hover();
        const filled = await shoot(page, button);
        expect.soft(await fillInset(page, filled, plain), name).toEqual(inset);
      }
      expect(names).toEqual(
        expect.arrayContaining(["refresh", "edit-collection", "share"])
      );
    });
  }
}

// In a narrow window the article is a drawer, and its actions are beside the window
// buttons, outside any capsule.
for (const theme of ["light", "dark"] as const) {
  test(`fills in the drawer's title bar stay clear of the buttons' edges in ${theme}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 640, height: 900 });
    const toggle = await bookmarkArticle(page, "red", theme);
    await expect(page.getByTestId("article-pane")).toHaveAttribute(
      "data-presentation",
      "drawer"
    );
    await page.mouse.move(0, 400);
    const share = control(page, "button", "share");
    expect(
      await fillInset(page, await shoot(page, toggle), await shoot(page, share))
    ).toEqual(inset);
    for (const name of ["share", "article-details", "close-article"]) {
      const button = control(page, "button", name);
      await page.mouse.move(0, 400);
      const plain = await shoot(page, button);
      await button.hover();
      const filled = await shoot(page, button);
      expect.soft(await fillInset(page, filled, plain), name).toEqual(inset);
      const box = (await button.boundingBox())!;
      expect.soft([box.width, box.height], name).toEqual([36, 36]);
    }
  });
}
