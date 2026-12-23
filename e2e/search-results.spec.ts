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
    const field = (await query
      .locator("xpath=ancestor::div[contains(@class,'MuiInputBase-root')]")
      .boundingBox())!;
    expect(filter.height).toBe(24);
    expect(filter.x).toBeCloseTo(field.x, 0);
    expect(filter.width).toBeCloseTo(field.width, 0);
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
