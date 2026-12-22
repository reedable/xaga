import { control, expect, startCapture, test } from "./fixtures";

// The theme sizes every MUI Button at the macOS regular control size: 1.5rem
// tall with 0.8125rem text. See src/theme/appTheme.ts.
for (const rootSize of [16, 20]) {
  test(`dialog buttons take the macOS regular size at root size ${rootSize}`, async ({
    page,
  }) => {
    await startCapture(page);
    await page.evaluate((size) => {
      document.documentElement.style.fontSize = `${size}px`;
    }, rootSize);
    await control(page, "button", "sidebar-topics-toggle").click();
    await control(page, "button", "add-topic").click();
    const save = control(page, "button", "save");
    await expect(save).toBeVisible();
    const metrics = await save.evaluate((element) => {
      const style = getComputedStyle(element);
      return {
        height: element.getBoundingClientRect().height,
        fontSize: parseFloat(style.fontSize),
      };
    });
    expect(metrics.height).toBeCloseTo(1.5 * rootSize, 1);
    expect(metrics.fontSize).toBeCloseTo(0.8125 * rootSize, 1);
  });
}

test("toolbar icon buttons are 2rem squares from the theme", async ({
  page,
}) => {
  await startCapture(page);
  const box = await control(page, "button", "refresh").first().boundingBox();
  expect(box?.width).toBeCloseTo(32, 1);
  expect(box?.height).toBeCloseTo(32, 1);
});
