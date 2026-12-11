import {
  waitForCaptureReady,
  expectSidebarSort,
  selectSidebarSort,
  control,
  test,
  expect,
  openArticle,
  reader,
} from "./fixtures";

for (const scenario of ["read-only", "read-only-delayed"]) {
  test(`${scenario}: browsing remains available while library writes are disabled`, async ({
    page,
  }) => {
    await page.goto(`/?scenario=${scenario}`);
    await control(
      page.getByRole("dialog"),
      "button",
      "continue-read-only"
    ).click();
    await waitForCaptureReady(page);
    const refresh = control(page, "button", "refresh").first();
    await expect(refresh).toBeDisabled();
    await refresh.locator("..").hover();
    await expect(page.getByRole("tooltip")).toBeVisible();
    await page.mouse.move(1400, 850);
    await openArticle(page, "A garden for every season");
    await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
      "A garden for every season"
    );
    const bookmark = control(page, "button", "bookmark-toggle");
    await bookmark.click();
    const popover = control(page, "dialog", "bookmark-palette");
    await expect(
      control(popover, "textbox", "article-comment")
    ).toHaveJSProperty("readOnly", true);
    await expect(control(popover, "button", "blue")).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(bookmark).toBeFocused();
    await expect(control(page, "button", "mark-all-read")).toBeDisabled();
    await control(page, "button", "share").click();
    await expect(control(page, "menuitem", "toggle-read")).toBeDisabled();
    await expect(control(page, "menuitem", "open-browser")).toBeEnabled();
    await page.keyboard.press("Escape");
    await control(page, "button", "sidebar-sort-trigger").click();
    await expect(
      control(page, "combobox", "sidebar-sort-select")
    ).toBeEnabled();
    await selectSidebarSort(page, "alphabetical");
    await expectSidebarSort(page, "alphabetical");
    await control(page, "textbox", "filter-collections").fill("Everyday");
    await page.keyboard.press("Escape");
    await control(page, "button", "sidebar-sort-trigger").click();
    await expect(control(page, "textbox", "filter-collections")).toHaveValue(
      "Everyday"
    );
  });
}

test("write ownership changes update the badge and explanation in place", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  const badge = control(page, "button", "library-options-trigger");
  await expect(badge).toHaveCount(0);
  const setReadOnly = (readOnly: boolean) =>
    page.evaluate(
      (value) =>
        (
          window as unknown as {
            xagaCapture: { setLibraryReadOnly: (value: boolean) => void };
          }
        ).xagaCapture.setLibraryReadOnly(value),
      readOnly
    );

  await setReadOnly(true);
  await expect(badge).toBeVisible();
  // Losing ownership does not interrupt with a prompt.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await badge.click();
  await expect(page.getByRole("dialog")).toHaveAttribute(
    "data-read-only-cause",
    "lock_unavailable"
  );
  await expect(page.getByRole("dialog")).toHaveAccessibleDescription(/\S/);

  await setReadOnly(false);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(badge).toHaveCount(0);
});
