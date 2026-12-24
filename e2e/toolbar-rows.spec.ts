import type { Page } from "@playwright/test";
import {
  control,
  expect,
  openArticle,
  selectFilter,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const box = async (page: Page, name: string) =>
  (await control(
    page.getByTestId("article-pane"),
    "button",
    name
  ).boundingBox())!;

test("the article's actions have a row of their own in a narrow pane", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  const row = page.getByTestId("article-actions");
  await expect(row).toHaveCount(0);
  expect((await box(page, "share")).y).toBe((await box(page, "refresh")).y);

  await page.setViewportSize({ width: 900, height: 900 });
  await expect(page.getByTestId("article-pane")).toHaveAttribute(
    "data-presentation",
    "inline"
  );
  await expect(row).toBeVisible();
  const actions = (await row.boundingBox())!;
  const back = await box(page, "back");
  const search = await box(page, "search");
  // Reload stays beside the address, between Back and Search.
  expect((await box(page, "refresh")).y).toBe(back.y);
  expect(actions.y).toBeGreaterThan(back.y + back.height);
  expect(actions.height).toBe(back.height);
  expect(actions.x).toBeCloseTo(back.x, 0);
  expect(actions.x + actions.width).toBeCloseTo(search.x + search.width, 0);
  // The buttons are at the end of the row, and the view is at its start.
  const view = (await page.getByTestId("article-view").boundingBox())!;
  const details = await box(page, "article-details");
  expect(view.x - actions.x).toBeLessThan(10);
  expect(details.x + details.width).toBeCloseTo(actions.x + actions.width, 0);
  for (const name of ["share", "bookmark-toggle", "article-details"])
    expect((await box(page, name)).y).toBe(actions.y);
  await testInfo.attach("two-rows", {
    body: await page.screenshot(),
    contentType: "image/png",
  });

  // An open menu closes when its button moves.
  await control(page, "button", "share").click();
  await expect(control(page, "menuitem", "show-qr")).toBeVisible();
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(row).toHaveCount(0);
  await expect(page.getByTestId("show-qr")).toHaveCount(0);
  await expect(control(page, "button", "share")).toBeVisible();
});

test("the article's actions are beside the window buttons in a drawer", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  for (const width of [700, 623, 400, 320]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(page.getByTestId("article-pane")).toHaveAttribute(
      "data-presentation",
      "drawer"
    );
    await expect(page.getByTestId("article-actions")).toHaveCount(0);
    const close = await box(page, "close-article");
    // 26px is `--traffic-light-center`.
    expect(close.y + close.height / 2).toBeCloseTo(26, 0);
    let end = 82;
    for (const place of [
      (await page.getByTestId("article-view").boundingBox())!,
      await box(page, "share"),
      await box(page, "bookmark-toggle"),
      await box(page, "article-details"),
      close,
    ]) {
      expect(place.x).toBeGreaterThanOrEqual(end - 0.1);
      expect(place.y + place.height / 2).toBeCloseTo(26, 0);
      end = place.x + place.width;
    }
    expect(end).toBeLessThanOrEqual(width);
    const back = await box(page, "back");
    expect(back.y).toBeGreaterThan(close.y + close.height);
    expect((await box(page, "refresh")).y).toBe(back.y);
    expect((await box(page, "search")).y).toBe(back.y);
    await testInfo.attach(`drawer-${width}`, {
      body: await page.screenshot(),
      contentType: "image/png",
    });
  }
  await control(page, "button", "share").click();
  // In Trash, Restore takes the place of the actions.
  await control(page, "menuitem", "move-article-to-trash").click();
  const restore = await box(page, "restore-article");
  expect(restore.y + restore.height / 2).toBeCloseTo(26, 0);
  expect(
    (await page.getByTestId("article-view").boundingBox())!.x
  ).toBeGreaterThanOrEqual(82);
  // Wider text, as with another font, shortens the status instead.
  await page.addStyleTag({
    content: "[data-testid=article-pane] * { letter-spacing: 0.06em; }",
  });
  expect(
    (await page.getByTestId("article-view").boundingBox())!.x
  ).toBeGreaterThanOrEqual(82);
  await expect(page.getByTestId("share")).toHaveCount(0);
});

test("the view selector shows its name wherever there is room", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  const view = page.getByTestId("article-view");
  const name = view.getByText("Reader", { exact: true });
  const icon = view.getByRole("combobox").locator("svg");
  for (const [width, named] of [
    [1440, true], // In a wide address bar.
    [1100, false], // In a short address bar.
    [1040, true], // In a row of its own.
    [900, true], // In a shorter one.
    [623, true], // Beside the window buttons.
    [320, false], // Beside them in the smallest window.
  ] as const) {
    await page.setViewportSize({ width, height: 900 });
    await expect(name, `${width}px`).toBeVisible({ visible: named });
    await expect(icon, `${width}px`).toBeVisible({ visible: !named });
  }
});
