import {
  expectFilter,
  selectFilter,
  control,
  openFilterPanel,
  expect,
  openArticle,
  test,
  waitForCaptureReady,
} from "./fixtures";

test("turning off indexing while browsing a Topic returns to All items", async ({
  page,
  context,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  const allItems = page.getByTestId("all-items").first();
  await expect(allItems).not.toHaveAttribute("aria-current", "true");

  await selectFilter(page, "saved");

  const title = "A garden for every season";
  await openArticle(page, title);
  await expect(control(page, "tab", "inspector-topics")).toBeVisible();

  const settings = await context.newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  const indexing = settings.locator('input[name="document-indexing"]');
  await expect(indexing).toBeChecked();
  await indexing.uncheck();

  await expect(page.getByTestId("sidebar-topics-toggle")).toHaveCount(0);
  await expect(page.getByTestId("search")).toHaveCount(0);
  await expect(page.locator("[data-collection-count]")).toHaveCount(0);
  await expect(allItems).toHaveAttribute("aria-current", "true");
  // The options still filter the list, but no collection is hidden without counts.
  await expectFilter(page, "saved");
  await expect(
    control(page, "list", "sidebar-feeds-list").getByRole("button", {
      name: "Field notes",
      exact: true,
    })
  ).toBeVisible();
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await selectFilter(page, "all");
  await expect(page.getByTestId("filter-items")).toHaveCount(0);
  await openFilterPanel(page);
  await control(page, "textbox", "filter-library").fill("garden");
  await expect(
    page.getByRole("button", { name: /A garden for every season/ })
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: /Following the water/ })
  ).toHaveCount(0);

  await openArticle(page, title);
  await expect(
    page.getByRole("tablist", { name: "Article details views" })
  ).toHaveCount(0);
  await expect(page.getByTestId("inspector-topics")).toHaveCount(0);

  await indexing.check();
  await expect(page.getByTestId("sidebar-topics-toggle")).toBeVisible();
  await expect(page.getByTestId("search")).toBeEnabled();
});
