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
