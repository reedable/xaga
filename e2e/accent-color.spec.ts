import { control, expect, startCapture, test } from "./fixtures";

// The interface has one accent, --accent on <html>. Everything accent-colored
// derives from it, so the platform accent reaches the app through that one
// variable. See src/index.css and src/theme/appTheme.ts.
test("accent-colored surfaces follow --accent", async ({ page }) => {
  await startCapture(page);
  const resolve = (accent: string) =>
    page.evaluate((value) => {
      document.documentElement.style.setProperty("--accent", value);
      const probe = document.createElement("div");
      document.body.append(probe);
      const read = (property: string, token: string) => {
        probe.style.cssText = `${property}: var(${token})`;
        return getComputedStyle(probe).getPropertyValue(property);
      };
      const colors = {
        accent: read("color", "--accent"),
        fill: read("background-color", "--accent-fill"),
        control: read("background-color", "--control-accent"),
      };
      probe.remove();
      return colors;
    }, accent);

  const red = await resolve("rgb(200, 0, 0)");
  expect(red.accent).toBe("rgb(200, 0, 0)");
  expect(red.fill).toBe("rgb(200, 0, 0)");
  // The default-button fill is the accent darkened for white text.
  expect(red.control).not.toBe(red.accent);

  const green = await resolve("rgb(0, 160, 0)");
  expect(green.accent).toBe("rgb(0, 160, 0)");
  expect(green.control).not.toBe(red.control);
});

test("the default button follows --accent", async ({ page }) => {
  await startCapture(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "button", "add-topic").click();
  await control(page, "textbox", "topic-title").fill("A new topic");
  await page.evaluate(() => {
    document.documentElement.style.setProperty("--accent", "rgb(200, 0, 0)");
  });
  // The accent darkened 12% toward black.
  await expect(control(page, "button", "save")).toHaveCSS(
    "background-color",
    "color(srgb 0.690196 0 0)"
  );
});
