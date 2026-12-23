import { control, expect, startCapture, test } from "./fixtures";

for (const [width, presentation] of [
  [1440, "inline panel"],
  [960, "drawer"],
] as const) {
  test(`Search filter fits the ${presentation} and lists annotations with articles`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await startCapture(page);
    await control(page, "button", "search").click();
    // Matches one article title and the annotation's title.
    const query = page.locator('input[name="search-query"]:visible');
    await query.fill("o");
    await query.press("Enter");

    const entries = page.locator('[data-testid="search-type-entries"]:visible');
    await expect(entries).toBeChecked();
    const group = page.getByRole("radiogroup").filter({ has: entries });
    await expect(group.getByRole("radio")).toHaveCount(3);
    const panel = group.locator("xpath=../..");
    await expect(panel.getByText("Begin with one question")).toBeVisible();
    await expect(panel.getByText("Following the water")).toBeVisible();

    const bounds = (await panel.boundingBox())!;
    const filter = (await group.boundingBox())!;
    // The filter lines up with the heading's and the results' text.
    const textLeft = (text: string | RegExp) =>
      panel
        .getByText(text)
        .first()
        .evaluate((element) => {
          const range = document.createRange();
          range.selectNodeContents(element);
          return range.getBoundingClientRect().left;
        });
    expect(filter.height).toBe(24);
    expect(filter.x).toBeCloseTo(await textLeft(/^Results for/), 1);
    expect(filter.x).toBeCloseTo(await textLeft("Following the water"), 1);
    expect(filter.x).toBeGreaterThanOrEqual(bounds.x);
    expect(filter.x + filter.width).toBeLessThanOrEqual(
      bounds.x + bounds.width
    );

    // A long query wraps the heading instead of widening the panel contents.
    await query.fill("o".repeat(120));
    await query.press("Enter");
    await expect
      .poll(async () => (await group.boundingBox())!.width)
      .toBe(filter.width);
  });
}
