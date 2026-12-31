// The article details button shows and hides the Inspector at every window size: beside
// the article where there is room, and otherwise in a drawer.
import type { Page } from "@playwright/test";
import {
  control,
  expect,
  openArticle,
  reader,
  selectFilter,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const workshop = "Making room for a workshop";
const wide = { width: 1440, height: 900 };
const narrow = { width: 900, height: 900 };

const button = (page: Page) => control(page, "button", "article-details");
const panel = (page: Page) =>
  page.getByRole("complementary", { name: "Article details" });
const drawer = (page: Page) =>
  page.getByRole("dialog", { name: "Article details" });
const readerWidth = async (page: Page) =>
  (await page.getByTestId("entry-reader").boundingBox())!.width;

async function expectPanel(page: Page, shown: boolean) {
  await expect(button(page)).toHaveAttribute("aria-pressed", String(shown));
  await expect(panel(page)).toHaveCount(shown ? 1 : 0);
}

test.describe("beside the article", () => {
  test("the button hides and shows the Inspector and keeps focus", async ({
    page,
  }) => {
    await startCapture(page);
    await openArticle(page, garden);
    await expectPanel(page, true);
    await expect(button(page)).toHaveAccessibleName("Article details");
    const beside = await readerWidth(page);

    await button(page).click();
    await expectPanel(page, false);
    // The article takes the space of the 20rem panel.
    await expect.poll(() => readerWidth(page)).toBeCloseTo(beside + 320, 0);
    await expect(page.getByRole("dialog")).toHaveCount(0);

    // Nothing in the hidden Inspector takes focus.
    await button(page).focus();
    await page.keyboard.press("Tab");
    expect(
      await page.evaluate(() => !!document.activeElement?.closest("aside"))
    ).toBe(false);

    await button(page).focus();
    await page.keyboard.press("Enter");
    await expectPanel(page, true);
    await expect(button(page)).toBeFocused();
    await expect.poll(() => readerWidth(page)).toBeCloseTo(beside, 0);
  });

  test("the Inspector stays hidden for other articles and window sizes", async ({
    page,
  }) => {
    await startCapture(page);
    await selectFilter(page, "all");
    await openArticle(page, garden);
    await button(page).click();
    await expectPanel(page, false);
    await openArticle(page, workshop);
    await expectPanel(page, false);
    await page.setViewportSize(narrow);
    await expect(button(page)).not.toHaveAttribute("aria-pressed");
    await page.setViewportSize(wide);
    await expectPanel(page, false);
  });

  test("the next launch keeps the choice", async ({ page }) => {
    await startCapture(page);
    await openArticle(page, garden);
    await button(page).click();
    await expectPanel(page, false);
    await startCapture(page);
    await openArticle(page, garden);
    await expectPanel(page, false);
  });

  test("annotation details open in the drawer while the Inspector is hidden", async ({
    page,
  }) => {
    await startCapture(page);
    await selectFilter(page, "all");
    await openArticle(page, workshop);
    await button(page).click();
    await expectPanel(page, false);
    await reader(page).locator("mark").first().click();
    await control(page, "button", "annotation-details").click();
    const details = page.getByRole("dialog", { name: "Annotation details" });
    await expect(details).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(details).toHaveCount(0);
    await expectPanel(page, false);
  });
});

test("the button opens the drawer in a narrow pane, whether or not the panel is hidden", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  for (const shown of [true, false]) {
    await page.setViewportSize(wide);
    if (!shown) await button(page).click();
    await expectPanel(page, shown);
    await page.setViewportSize(narrow);
    await expect(button(page)).toHaveAttribute("aria-haspopup", "dialog");
    await button(page).click();
    await expect(drawer(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(drawer(page)).toHaveCount(0);
    await expect(button(page)).toBeFocused();
    // Widening an open drawer closes it and leaves the choice as it was.
    await button(page).click();
    await page.setViewportSize(wide);
    await expect(drawer(page)).toHaveCount(0);
    await expectPanel(page, shown);
    // Focus is on the panel, or on the button when there is no panel.
    await expect(
      shown ? panel(page).getByRole("tab", { selected: true }) : button(page)
    ).toBeFocused();
  }
});

test("the button works for an article in Trash", async ({ page }) => {
  await startCapture(page, "light", "reader-overflow");
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();
  await expect(control(page, "button", "restore-article")).toBeVisible();
  await expectPanel(page, true);
  await button(page).click();
  await expectPanel(page, false);
  await button(page).click();
  await expectPanel(page, true);

  // The smallest window has room for it too.
  for (const width of [narrow.width, 320]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(button(page)).toBeInViewport({ ratio: 1 });
    await button(page).click();
    // The drawer shows what the panel shows, with the tags read-only.
    await control(drawer(page), "tab", "inspector-related").click();
    await expect(
      drawer(page).getByRole("list").getByRole("button").first()
    ).toBeVisible();
    await control(drawer(page), "tab", "inspector-tags").click();
    await expect(
      drawer(page).getByRole("button", { name: "Outdoors" })
    ).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(drawer(page)).toHaveCount(0);
  }
});

test.describe("motion", () => {
  type Recording = { reader: number[]; content: number[]; moved: boolean };

  /** Presses a toolbar button and records each width that the article and the Inspector's
   *  content are laid out at, until nothing on the page moves. */
  async function record(
    page: Page,
    name: "article-details" | "search"
  ): Promise<Recording> {
    // The Inspector's first queries and the button's own hover must be over.
    await expect(control(page, "button", name)).toBeVisible();
    await control(page, "button", name).hover();
    return page.evaluate(async (name) => {
      const frame = document.querySelector('[data-testid="entry-reader"]')!;
      const aside = document.querySelector("aside")!;
      const content = aside.querySelector('[role="tablist"]')!;
      const button = document.querySelector<HTMLElement>(
        `[data-testid="${name}"]`
      )!;
      const widths = new Map<Element, number[]>([
        [frame, []],
        [content, []],
      ]);
      const observer = new ResizeObserver((entries) => {
        for (const { target } of entries) {
          const seen = widths.get(target)!;
          const width = Math.round(target.getBoundingClientRect().width);
          if (seen.at(-1) !== width) seen.push(width);
        }
      });
      const nextFrame = () =>
        new Promise((resolve) => requestAnimationFrame(resolve));
      for (const element of widths.keys()) observer.observe(element);
      await nextFrame();
      await nextFrame();

      let moved = false;
      const onRun = ({ target }: Event) => {
        const element = target as Element;
        if (aside.contains(element) || element.contains(aside)) moved = true;
      };
      document.addEventListener("transitionrun", onRun);
      document.addEventListener("animationstart", onRun);
      button.click();
      // The setting is saved before the panel moves, so wait for it to take effect.
      let still = 0;
      for (let count = 0; count < 600 && still < 20; count++) {
        await nextFrame();
        still = document.getAnimations().some(
          // Progress bars run without end.
          ({ playState, effect }) =>
            playState === "running" &&
            effect?.getComputedTiming().endTime !== Infinity
        )
          ? 0
          : still + 1;
      }
      observer.disconnect();
      document.removeEventListener("transitionrun", onRun);
      document.removeEventListener("animationstart", onRun);
      return {
        reader: widths.get(frame)!,
        content: widths.get(content)!,
        moved,
      };
    }, name);
  }

  for (const motion of ["no-preference", "reduce"] as const)
    test(`the article is laid out once for each change, with motion ${motion}`, async ({
      page,
    }) => {
      await page.emulateMedia({ reducedMotion: motion });
      await startCapture(page);
      await openArticle(page, garden);
      const beside = Math.round(await readerWidth(page));
      const alone = beside + 320;

      const hiding = await record(page, "article-details");
      await expectPanel(page, false);
      expect(hiding.reader).toEqual([beside, alone]);
      const showing = await record(page, "article-details");
      await expectPanel(page, true);
      expect(showing.reader).toEqual([alone, beside]);

      for (const { content, moved } of [hiding, showing]) {
        // The Inspector's content keeps its width while the panel moves.
        expect(content).toHaveLength(1);
        expect(moved).toBe(motion === "no-preference");
      }
    });

  test("the article makes room once for Search while the Inspector is hidden", async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await startCapture(page);
    await openArticle(page, garden);
    const beside = Math.round(await readerWidth(page));
    await expect(button(page)).toBeVisible();
    await button(page).click();
    await expectPanel(page, false);
    await expect.poll(() => readerWidth(page)).toBeCloseTo(beside + 320, 0);

    expect((await record(page, "search")).reader).toEqual([
      beside + 320,
      beside,
    ]);
    const search = (await page.getByTestId("search-inline").boundingBox())!;
    const article = (await page.getByTestId("entry-reader").boundingBox())!;
    expect(article.x + article.width).toBeLessThanOrEqual(search.x + 0.5);
    await page.keyboard.press("Escape");
    await expect.poll(() => readerWidth(page)).toBeCloseTo(beside + 320, 0);
    await expectPanel(page, false);
  });
});

test("there is no button without an article", async ({ page }) => {
  await startCapture(page);
  await expect(page.getByTestId("reader-empty")).toBeVisible();
  await expect(button(page)).toHaveCount(0);
});
