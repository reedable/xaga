import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  openArticle,
  reader,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

// Its body is saved; "Following the water" has none, so opening it downloads it.
const saved = "A garden for every season";
const unsaved = "Following the water";

const bar = (page: Page) => page.getByTestId("article-load-progress");
const pane = (page: Page) => page.getByTestId("article-pane");
const finishLoad = (page: Page) =>
  page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-article-load"))
  );
const reload = (page: Page) => control(pane(page), "button", "refresh").click();

/** The boxes that must not change while the bar is shown. */
const layout = (page: Page) =>
  pane(page).evaluate((element) => {
    const field = element.querySelector('input[name="article-url"]')!;
    const capsule = field.parentElement!;
    return [
      field,
      capsule,
      ...capsule.querySelectorAll("button"),
      element.querySelector("iframe")!,
    ].map((item) => {
      const { x, y, width, height } = item.getBoundingClientRect();
      return { x, y, width, height };
    });
  });

for (const theme of ["light", "dark"] as const)
  for (const width of [1400, 380]) {
    test(`the bar sits inside the address bar and moves nothing at ${width}px in the ${theme} theme`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width: 1400, height: 900 });
      await startCapture(page, theme, "article-load");
      await openArticle(page, saved);
      await expect(pane(page).locator("iframe")).toBeVisible();
      await page.setViewportSize({ width, height: 900 });
      await expect(pane(page).locator("iframe")).toBeVisible();
      await expect(bar(page)).toHaveCount(0);
      // The pointer rests on Refresh in both measurements.
      await control(pane(page), "button", "refresh").hover();
      const before = await layout(page);

      await reload(page);
      await expect(bar(page)).toBeVisible();
      expect(await layout(page)).toEqual(before);
      const position = await bar(page).evaluate((element) => {
        const track = element.parentElement!;
        const capsule = track.parentElement!;
        const fill = element.firstElementChild!;
        fill.getAnimations()[0].currentTime = 5000;
        const box = capsule.getBoundingClientRect();
        const own = element.getBoundingClientRect();
        return {
          bottom: own.bottom - box.bottom,
          left: own.left - box.left,
          right: own.right - box.right,
          filled: fill.getBoundingClientRect().width / own.width,
          clipped: getComputedStyle(track).overflow,
          sameCorners:
            getComputedStyle(track).borderRadius ===
            getComputedStyle(capsule).borderRadius,
          pointer: getComputedStyle(element).pointerEvents,
        };
      });
      expect(position.bottom).toBeCloseTo(0, 1);
      expect(position.left).toBeCloseTo(0, 1);
      expect(position.right).toBeCloseTo(0, 1);
      expect(position.filled).toBeGreaterThan(0.49);
      expect(position.filled).toBeLessThan(0.6);
      expect(position).toMatchObject({
        clipped: "hidden",
        sameCorners: true,
        pointer: "none",
      });
      const path = testInfo.outputPath("address-bar.png");
      await pane(page).screenshot({ path });
      await testInfo.attach("address-bar", { path, contentType: "image/png" });

      await finishLoad(page);
      await expect(bar(page)).toHaveCount(0);
      expect(await layout(page)).toEqual(before);
    });
  }

test("the bar shows while a page is downloaded to open it, and not for a saved article", async ({
  page,
}) => {
  await page.addInitScript(() => {
    new MutationObserver(() => {
      if (document.querySelector('[data-testid="article-load-progress"]'))
        document.documentElement.dataset.sawProgress = "true";
    }).observe(document, { childList: true, subtree: true });
  });
  await startCapture(page, "light", "article-load");
  await openArticle(page, saved);
  await expect(pane(page).locator("iframe")).toBeVisible();
  await expect(page.locator("html")).not.toHaveAttribute("data-saw-progress");

  await articleButton(page, unsaved).click();
  await expect(bar(page)).toBeVisible();
  await finishLoad(page);
  await expect(reader(page).locator("article")).toContainText(
    "Downloaded article body."
  );
  await expect(bar(page)).toHaveCount(0);
});

test("Reload becomes Stop while the page loads", async ({ page }) => {
  await startCapture(page, "light", "article-load");
  await openArticle(page, saved);
  const button = control(pane(page), "button", "refresh");
  const reloadIcon = await button.innerHTML();
  await button.click();
  await expect(bar(page)).toBeVisible();
  expect(await button.innerHTML()).not.toBe(reloadIcon);

  await button.click();
  await expect(bar(page)).toHaveCount(0);
  expect(await button.innerHTML()).toBe(reloadIcon);
  await expect(pane(page).locator("iframe")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);

  await button.click();
  await expect(bar(page)).toBeVisible();
  await finishLoad(page);
  await expect(bar(page)).toHaveCount(0);
  expect(await button.innerHTML()).toBe(reloadIcon);
});

test("Stop ends the download that opens an article, and Reload starts it again", async ({
  page,
}) => {
  await startCapture(page, "light", "article-load");
  const button = control(pane(page), "button", "refresh");
  await openArticle(page, saved);
  await expect(pane(page).locator("iframe")).toBeVisible();
  const reloadIcon = await button.innerHTML();

  await articleButton(page, unsaved).click();
  await expect(bar(page)).toBeVisible();
  await expect.poll(() => button.innerHTML()).not.toBe(reloadIcon);
  await button.click();
  await expect(bar(page)).toHaveCount(0);
  expect(await button.innerHTML()).toBe(reloadIcon);
  // The summary takes the place of the body.
  await expect(reader(page).locator("article")).toContainText(/\S/);
  await expect(page.getByRole("alert")).toHaveCount(0);

  await button.click();
  await expect(bar(page)).toBeVisible();
  await finishLoad(page);
  await expect(reader(page).locator("article")).toContainText(
    "Downloaded article body."
  );
  expect(await button.innerHTML()).toBe(reloadIcon);
});

test("a stopped page that is not in the library says so", async ({ page }) => {
  await startCapture(page, "light", "article-load");
  await openArticle(page, saved);
  const address = control(pane(page), "textbox", "article-url").or(
    pane(page).locator('input[name="article-url"]')
  );
  await address.fill("https://unsaved.example/page");
  await address.press("Enter");
  await expect(bar(page)).toBeVisible();
  await control(pane(page), "button", "refresh").click();
  await expect(bar(page)).toHaveCount(0);
  await expect(page.getByTestId("reader-empty")).toHaveRole("status");
});

test("the bar for Show original site stays with its article", async ({
  page,
}) => {
  await startCapture(page, "light", "article-load");
  await openArticle(page, saved);
  await control(pane(page), "button", "original-site").click();
  await expect(bar(page)).toBeVisible();
  await openArticle(page, "Making room for a workshop");
  await expect(bar(page)).toHaveCount(0);
  await openArticle(page, saved);
  await expect(bar(page)).toBeVisible();
  await finishLoad(page);
  await expect(bar(page)).toHaveCount(0);
});

for (const [reducedMotion, timing] of [
  ["no-preference", "linear"],
  ["reduce", "steps(10)"],
] as const)
  test(`the bar fills with ${timing} timing when motion is ${reducedMotion}`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await page.goto("/?scenario=article-load");
    await waitForCaptureReady(page);
    await openArticle(page, saved);
    await reload(page);
    const fill = bar(page).locator("> div");
    await expect(fill).toHaveCSS("animation-timing-function", timing);
    await expect(fill).toHaveCSS("animation-duration", "10s");
    await finishLoad(page);
    await expect(bar(page)).toHaveCount(0);
  });
