import {
  control,
  expect,
  setSidebarVisible,
  startCapture,
  test,
} from "./fixtures";

test("the Sidebar toggle hides and shows the Sidebar from either button group", async ({
  page,
}) => {
  await startCapture(page);
  const toggle = control(page, "button", "sidebar-toggle");
  const resize = page.getByTestId("sidebar-column-resize");
  await expect(toggle).toHaveCount(1);
  await expect(toggle).toHaveAccessibleName("Show Sidebar");
  await expect(toggle).toHaveAttribute("title", "Show Sidebar");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");

  // The Sidebar fills the height of the row, as the other columns do.
  const columnHeight = (await page.locator("#sidebar-column").boundingBox())!
    .height;
  const listHeight = (await page.locator("#entity-list-column").boundingBox())!
    .height;
  expect(columnHeight).toBeCloseTo(listHeight, 0);

  // In the Sidebar's group it follows Refresh.
  const refresh = control(page, "button", "refresh").first();
  const refreshBox = (await refresh.boundingBox())!;
  const toggleBox = (await toggle.boundingBox())!;
  expect(toggleBox.x).toBeGreaterThanOrEqual(refreshBox.x + refreshBox.width);

  await toggle.click();
  await expect(resize).toHaveCount(0);
  await expect(toggle).toHaveCount(1);
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(control(page, "button", "sidebar-filter-trigger")).toHaveCount(
    0
  );

  // In the List View's group it follows Refresh, and Filter is absent.
  const listRefresh = control(page, "button", "refresh-collection");
  const listRefreshBox = (await listRefresh.boundingBox())!;
  const listToggleBox = (await toggle.boundingBox())!;
  expect(listToggleBox.x).toBeGreaterThanOrEqual(
    listRefreshBox.x + listRefreshBox.width
  );

  await toggle.click();
  await expect(resize).toHaveCount(1);
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
});

test("the Sidebar toggle works from the keyboard and follows the menu item", async ({
  page,
}) => {
  await startCapture(page);
  const toggle = control(page, "button", "sidebar-toggle");
  const resize = page.getByTestId("sidebar-column-resize");

  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(resize).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  await setSidebarVisible(page, true);
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await setSidebarVisible(page, false);
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
});

test("the hidden-Sidebar button group keeps the collection Edit button", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "sidebar-toggle").click();
  await page.getByRole("combobox", { name: /Browse collections/ }).click();
  await page
    .getByRole("option", { name: "Everyday discoveries" })
    .first()
    .click();
  const edit = control(page, "button", "edit-collection");
  const toggle = control(page, "button", "sidebar-toggle");
  await expect(edit).toBeVisible();
  const editBox = (await edit.boundingBox())!;
  const toggleBox = (await toggle.boundingBox())!;
  expect(editBox.x + editBox.width).toBeLessThanOrEqual(toggleBox.x);
});

test("the Sidebar slides its width when motion is allowed, and the List View header changes at once", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startCapture(page);
  const column = page.locator("#sidebar-column");
  // The frame around the column is what animates; the column keeps its width.
  const frame = page.locator(".MuiCollapse-root:has(#sidebar-column)");
  const frameWidth = async () => (await frame.boundingBox())?.width ?? 0;
  const full = await frameWidth();
  const listColumn = page.locator("#entity-list-column");
  const listWidth = (await listColumn.boundingBox())!.width;
  await control(page, "button", "sidebar-toggle").click();

  // The header already offers the List View's own group, while the Sidebar
  // is still on its way out and cannot take focus.
  await expect(control(page, "button", "refresh-collection")).toBeVisible();
  await expect(column).toHaveAttribute("inert", "");
  await expect.poll(frameWidth).toBeLessThan(full);
  expect(await frameWidth()).toBeGreaterThan(0);

  // Each column keeps its own width throughout; the Sidebar's does not
  // change theirs.
  expect((await listColumn.boundingBox())!.width).toBeCloseTo(listWidth, 0);

  await expect(column).toHaveCount(0);
  await expect(page.getByTestId("sidebar-column-resize")).toHaveCount(0);

  await control(page, "button", "sidebar-toggle").click();
  await expect.poll(frameWidth).toBeGreaterThan(0);
  await expect.poll(frameWidth).toBeCloseTo(full, 0);
  await expect(column).not.toHaveAttribute("inert", "");
});

test("the List View header changes height gradually when the Sidebar is hidden", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startCapture(page);
  await page.evaluate(() => {
    const target = window as unknown as { heights: number[]; done: boolean };
    target.heights = [];
    target.done = false;
    const header = document.querySelector(
      '[data-testid="entity-list-header"]'
    )!;
    const start = performance.now();
    const sample = () => {
      target.heights.push(header.getBoundingClientRect().height);
      if (performance.now() - start < 800) requestAnimationFrame(sample);
      else target.done = true;
    };
    sample();
  });
  await control(page, "button", "sidebar-toggle").click();
  await expect
    .poll(() =>
      page.evaluate(() => (window as unknown as { done: boolean }).done)
    )
    .toBe(true);
  const heights = await page.evaluate(
    () => (window as unknown as { heights: number[] }).heights
  );
  const first = heights[0];
  const last = heights[heights.length - 1];
  expect(last).toBeGreaterThan(first);
  // Some frame lies strictly between the two heights: it did not jump.
  expect(heights.some((h) => h > first + 1 && h < last - 1)).toBe(true);
});
