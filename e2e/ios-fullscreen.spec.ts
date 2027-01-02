import type { Page } from "@playwright/test";
import {
  articleButton,
  expect,
  openArticle,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const pane = (page: Page) => page.getByTestId("article-pane");
const fullscreen = (page: Page) => page.getByTestId("article-fullscreen");
const close = (page: Page) => page.getByTestId("close-swiped-article");

/** Answers the app's check for iOS as iOS does. */
test.beforeEach(({ page }) =>
  page.addInitScript(() => {
    const supports = CSS.supports.bind(CSS);
    CSS.supports = (...args: [string, string?]) =>
      args[0] === "-webkit-touch-callout" ||
      supports(...(args as [string, string]));
  })
);

/** Moves one finger sideways across the element. */
const swipe = (page: Page, selector: string, distance: number) =>
  page.locator(selector).evaluate((element, distance) => {
    const { left, top, width } = element.getBoundingClientRect();
    const send = (type: string, x: number) => {
      const touch = new Touch({
        identifier: 1,
        target: element,
        clientX: x,
        clientY: top + 20,
      });
      element.dispatchEvent(
        new TouchEvent(type, { bubbles: true, touches: [touch] })
      );
    };
    send("touchstart", left + width / 2);
    send("touchmove", left + width / 2 + distance);
  }, distance);

async function expectWholeWindow(page: Page) {
  await expect(pane(page)).toHaveAttribute("data-presentation", "drawer");
  const { width } = page.viewportSize()!;
  await expect
    .poll(async () => {
      const box = (await pane(page).boundingBox())!;
      return [box.x, box.width];
    })
    .toEqual([0, width]);
}

test("the button opens the article over the window and then closes it", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await expect(pane(page)).toHaveAttribute("data-presentation", "inline");
  const place = await fullscreen(page).boundingBox();

  await fullscreen(page).focus();
  await page.keyboard.press("Enter");
  await expectWholeWindow(page);
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(close(page)).toBeFocused();
  await expect(close(page)).toHaveAccessibleName(/\S/);
  expect(await close(page).boundingBox()).toEqual(place);

  await page.keyboard.press("Enter");
  await expect(pane(page)).toHaveAttribute("data-presentation", "inline");
  await expect(fullscreen(page)).toBeFocused();
  await expect(fullscreen(page)).toHaveAccessibleName(/\S/);
});

test("a swipe on the list opens the article over the window, and focus returns to the list", async ({
  page,
}) => {
  await startCapture(page);
  // With no article selected, too.
  await swipe(page, "#entity-list-column", -120);
  await expectWholeWindow(page);
  await close(page).click();
  await expect(pane(page)).toHaveAttribute("data-presentation", "inline");

  await openArticle(page, garden);
  await swipe(page, "#entity-list-column", -120);
  await expectWholeWindow(page);
  await swipe(page, "[data-article-toolbar]", 120);
  await expect(pane(page)).toHaveAttribute("data-presentation", "inline");
  await expect(articleButton(page, garden)).toBeFocused();
});

test("a narrow window has no Fullscreen button, because the article already fills it", async ({
  page,
}) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await startCapture(page);
  await articleButton(page, garden).click();
  await expectWholeWindow(page);
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(close(page)).toHaveCount(0);
});
