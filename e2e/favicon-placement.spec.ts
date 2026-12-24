import { control, expect, openArticle, test } from "./fixtures";

const withIcon = "A garden for every season";
const withoutIcon = "Following the water";

async function placement(page: import("@playwright/test").Page) {
  return control(page, "button", "original-site").evaluate((button) => {
    const capsule = button
      .closest("[class*='Capsule']")!
      .getBoundingClientRect();
    const icon = button.querySelector("img, svg")!.getBoundingClientRect();
    return {
      iconCenter: icon.top + icon.height / 2,
      capsuleCenter: capsule.top + capsule.height / 2,
      insideTop: icon.top - capsule.top,
      insideBottom: capsule.bottom - icon.bottom,
      insideLeft: icon.left - capsule.left,
    };
  });
}

for (const width of [1400, 900, 520]) {
  test(`site icon is centered inside the address bar capsule at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/?scenario=favicon-placement");
    await openArticle(page, withIcon);
    await expect(
      control(page, "button", "original-site").locator("img")
    ).toBeVisible();
    for (const title of [withIcon, withoutIcon]) {
      if (title === withoutIcon) {
        // Below the drawer width the open article covers the list.
        const close = page.getByRole("button", { name: "Close article" });
        if (await close.isVisible()) await close.click();
        await openArticle(page, withoutIcon);
      }
      const box = await placement(page);
      // The 0.0625rem outline is drawn over the capsule's edge.
      expect(box.iconCenter, title).toBeCloseTo(box.capsuleCenter, 1);
      expect(box.insideTop, title).toBeGreaterThanOrEqual(1);
      expect(box.insideBottom, title).toBeGreaterThanOrEqual(1);
      expect(box.insideLeft, title).toBeGreaterThanOrEqual(1);
    }
  });
}
