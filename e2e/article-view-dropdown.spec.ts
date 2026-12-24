import { expect, openArticle, test } from "./fixtures";

for (const width of [1400, 520]) {
  test(`article view dropdown is 1.5rem and has no rule before Refresh at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/?scenario=feed-article-view");
    await openArticle(page, "A garden for every season");
    const view = page.getByTestId("article-view");
    const box = await view.evaluate((element) => {
      const root = element.matches(".MuiInputBase-root")
        ? element
        : element.querySelector(".MuiInputBase-root")!;
      const style = getComputedStyle(element.parentElement!);
      return {
        height: root.getBoundingClientRect().height,
        rem: parseFloat(getComputedStyle(document.documentElement).fontSize),
        ruleWidth: style.borderInlineEndWidth,
      };
    });
    expect(box.height).toBeCloseTo(1.5 * box.rem, 1);
    expect(box.ruleWidth).toBe("0px");
    const refresh = page.getByTestId("article-pane").getByTestId("refresh");
    await expect(refresh).toBeVisible();
    const refreshBox = await refresh.boundingBox();
    expect(refreshBox!.height).toBeGreaterThan(box.height);
  });
}

test("article view menu options do not wrap", async ({ page }) => {
  await page.goto("/?scenario=feed-article-view");
  await openArticle(page, "A garden for every season");
  await page.getByTestId("article-view").getByRole("combobox").click();
  for (const option of await page.getByRole("option").all()) {
    const lines = await option.evaluate((element) => {
      // Layout height, not the painted box: the open menu scales in, and the
      // text area is the height without the option padding.
      const style = getComputedStyle(element);
      const text =
        element.clientHeight -
        parseFloat(style.paddingTop) -
        parseFloat(style.paddingBottom);
      return text / parseFloat(style.lineHeight);
    });
    expect(lines).toBeLessThan(1.2);
  }
});
