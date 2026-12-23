import { control, expect, test, waitForCaptureReady } from "./fixtures";

test("Appearance settings turn Xaga's palette layer off and on", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  await control(page, "button", "settings-appearance").click();
  const setting = control(page, "switch", "xaga-colors");
  const root = page.locator("html");
  await expect(setting).toBeChecked();
  await expect(setting).toHaveAccessibleDescription(/\S/);
  await expect(root).toHaveAttribute("data-palette", "macos xaga");
  await setting.uncheck();
  await expect(root).toHaveAttribute("data-palette", "macos");
  await setting.check();
  await expect(root).toHaveAttribute("data-palette", "macos xaga");
});
