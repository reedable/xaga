import {
  addFromSidebar,
  control,
  expect,
  startCapture,
  test,
} from "./fixtures";

// The interface has one accent, --accent on <html>. Everything accent-colored
// derives from it, so the platform accent reaches the app through that one
// variable. See src/palette/ and src/theme/appTheme.ts.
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
  // As in macOS, the default button fills with the accent itself.
  expect(red.control).toBe("rgb(200, 0, 0)");

  const green = await resolve("rgb(0, 160, 0)");
  expect(green.accent).toBe("rgb(0, 160, 0)");
  expect(green.control).toBe("rgb(0, 160, 0)");
});

test("the default button follows --accent", async ({ page }) => {
  await startCapture(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await addFromSidebar(page, "add-topic");
  await control(page, "textbox", "topic-title").fill("A new topic");
  await page.evaluate(() => {
    document.documentElement.style.setProperty("--accent", "rgb(200, 0, 0)");
  });
  await expect(control(page, "button", "save")).toHaveCSS(
    "background-color",
    "rgb(200, 0, 0)"
  );
});

test("the selected sidebar Collection's icon is bolder and follows --accent", async ({
  page,
}) => {
  await startCapture(page);
  await page.evaluate(() => {
    document.documentElement.style.setProperty("--accent", "rgb(200, 0, 0)");
  });
  const imported = control(page, "button", "imported");
  const trash = control(page, "button", "trash");
  const readIcon = (row: typeof trash) =>
    row.locator("svg > g").evaluate((line) => {
      const { color, strokeWidth } = getComputedStyle(line);
      return { color, width: parseFloat(strokeWidth) };
    });
  const plain = await readIcon(trash);
  expect(plain.color).not.toBe("rgb(200, 0, 0)");

  await trash.click();
  await expect(trash).toHaveAttribute("aria-current", "true");
  const selected = await readIcon(trash);
  expect(selected.color).toBe("rgb(200, 0, 0)");
  // The bold title alone would make the line a third wider.
  expect(selected.width).toBeGreaterThan(plain.width * 1.5);

  await imported.click();
  await expect(imported).toHaveAttribute("aria-current", "true");
  expect(await readIcon(trash)).toEqual(plain);
});
