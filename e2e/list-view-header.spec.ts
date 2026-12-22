import {
  selectFilter,
  startCapture,
  articleButton,
  control,
  openFilterPanel,
  setSidebarVisible,
  test,
  expect,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

test("the ListView header has no Filter items input in any collection", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  const header = page.getByTestId("entity-list-header");
  await expect(header).toBeVisible();
  await expect(page.getByTestId("filter-items")).toHaveCount(0);
  await expect(page.getByLabel("Filter items")).toHaveCount(0);
  await expect(
    page.getByRole("combobox", { name: /Filter items/ })
  ).toHaveCount(0);
  await expect(header.getByRole("textbox")).toHaveCount(0);
  await expect(
    header.getByRole("button", { name: "Clear filter" })
  ).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toBeVisible();

  // Tab order through the selectable header reaches only the remaining controls.
  await setSidebarVisible(page, false);
  await expect(page.getByTestId("filter-items")).toHaveCount(0);
  await control(page, "button", "refresh-collection").focus();
  await page.keyboard.press("Tab");
  await expect(control(page, "button", "sidebar-toggle")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(control(page, "combobox", "collection-selector")).toBeFocused();
});

test("the Filter library panel still narrows the list", async ({ page }) => {
  await startCapture(page);
  await selectFilter(page, "all");
  await openFilterPanel(page);
  const library = control(page, "combobox", "filter-library");
  await library.fill("proj");
  await library.press("ArrowDown");
  await library.press("Enter");
  await expect(articleButton(page, garden)).toHaveCount(0);
  await expect(articleButton(page, "Making room for a workshop")).toBeVisible();
});
