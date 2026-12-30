import type { Page } from "@playwright/test";
import { control, expect, test, waitForCaptureReady } from "./fixtures";

async function openReadOnly(page: Page) {
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  return control(page, "button", "library-options-trigger");
}

for (const rootSize of [16, 24]) {
  test(`the read-only lock is clear of the window buttons at ${rootSize}px`, async ({
    page,
  }) => {
    const lock = await openReadOnly(page);
    await page.evaluate((size) => {
      document.documentElement.style.fontSize = `${size}px`;
    }, rootSize);
    await expect(async () => {
      const box = (await lock.boundingBox())!;
      const lights = (await page
        .getByTestId("traffic-light-spacer")
        .boundingBox())!;
      const add = (await control(page, "button", "sidebar-add").boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(lights.x + lights.width);
      expect(box.x + box.width).toBeLessThanOrEqual(add.x);
      expect(
        Math.abs(box.y + box.height / 2 - add.y - add.height / 2)
      ).toBeLessThan(2);
    }).toPass({ timeout: 3_000 });
  });
}

test("the read-only lock is an icon with a name and a tooltip", async ({
  page,
}) => {
  const lock = await openReadOnly(page);
  await expect(lock).toHaveAccessibleName(/\S/);
  await expect(lock.locator("svg")).toBeVisible();
  await expect(lock).toHaveText("");
  await expect(lock).toHaveAttribute("title", /\S/);
});

test("the read-only control opens the explanation with the pointer and keyboard", async ({
  page,
}) => {
  const lock = await openReadOnly(page);
  const dialog = page.getByRole("dialog");
  await lock.click();
  await expect(dialog).toBeVisible();
  await control(dialog, "button", "continue-read-only").click();
  await expect(dialog).toBeHidden();
  await lock.focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toBeVisible();
});
