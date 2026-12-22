import {
  control,
  expect,
  openFilterPanel,
  startCapture,
  test,
} from "./fixtures";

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

test("every button in a toolbar capsule fills the capsule", async ({
  page,
}) => {
  await startCapture(page);
  const rows = await page.evaluate(() =>
    [...document.querySelectorAll("[class*='Capsule']")].flatMap((capsule) => {
      const outer = capsule.getBoundingClientRect();
      return [...capsule.querySelectorAll("button")].map((button) => {
        const box = button.getBoundingClientRect();
        return {
          name: button.getAttribute("aria-label") ?? button.textContent,
          height: box.height,
          capsule: outer.height,
        };
      });
    })
  );
  expect(rows.length).toBeGreaterThan(0);
  for (const row of rows) expect(row.height, row.name ?? "").toBe(row.capsule);
});

test("icon-only buttons are squares at the control height", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "button", "add-topic").click();
  const box = await page
    .getByRole("button", { name: "Increase threshold" })
    .boundingBox();
  expect(box?.width).toBeCloseTo(24, 1);
  expect(box?.height).toBeCloseTo(24, 1);
});

test("Autocomplete indicators are squares in the Sidebar filter and the Smart Folder dialog", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  const filter = control(page, "combobox", "filter-library");
  await filter.fill("proj");
  const sidebar = page
    .getByTestId("filter-library")
    .locator(
      ".MuiAutocomplete-popupIndicator, .MuiAutocomplete-clearIndicator"
    );
  await expect(sidebar.first()).toBeVisible();

  await control(page, "button", "add-shortcut-group").click();
  await page.getByTestId("create-smart-folder").click();
  const dialog = page.getByRole("dialog");
  const field = dialog.getByTestId("smart-folder-tagIds");
  await field.getByRole("combobox").fill("a");

  for (const indicator of [
    ...(await sidebar.all()),
    ...(await field.locator(".MuiAutocomplete-endAdornment button").all()),
  ]) {
    const box = await indicator.boundingBox();
    expect(box?.width).toBeCloseTo(box?.height ?? 0, 1);
  }
});

test("the default button fills with the app accent where the system accent is unavailable", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "button", "add-topic").click();
  await control(page, "textbox", "topic-title").fill("A new topic");
  await expect(control(page, "button", "save")).toHaveCSS(
    "background-color",
    "color(srgb 0.0345098 0.345098 0.73851)"
  );
});
