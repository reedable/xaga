import {
  control,
  expect,
  openArticle,
  reader,
  startCapture,
  test,
} from "./fixtures";

const topicTitle = "Everyday discoveries";

test("opens a similar Topic from the inline Article Inspector with its sidebar section closed", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, "A garden for every season");

  const topicsToggle = control(page, "button", "sidebar-topics-toggle");
  await expect(topicsToggle).toHaveAttribute("aria-pressed", "false");
  const inspector = page.getByRole("complementary", {
    name: "Article details",
  });
  const tab = control(inspector, "tab", "inspector-topics");
  await tab.click();
  const row = inspector.getByRole("button", { name: topicTitle, exact: true });
  await row.focus();
  await page.keyboard.press("Enter");

  await expect(
    page.getByTestId("entity-list-header").getByTestId("all-items")
  ).toHaveText(topicTitle);
  await expect(topicsToggle).toHaveAttribute("aria-pressed", "false");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(row).toBeVisible();
});

test("opens a similar Topic from an Annotation drawer and restores focus", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "filter-all").click();
  await openArticle(page, "Making room for a workshop");
  await reader(page).locator("mark").first().click();
  const opener = control(page, "button", "annotation-details");
  await opener.click();

  const drawer = page.getByRole("dialog", { name: "Annotation details" });
  await control(drawer, "tab", "inspector-topics").click();
  await drawer.getByRole("button", { name: topicTitle, exact: true }).click();
  await expect(drawer).toHaveCount(0);
  await expect(opener).toBeFocused();
  await expect(
    page.getByTestId("entity-list-header").getByTestId("all-items")
  ).toHaveText(topicTitle);
});

test("keeps the Topics tab selected and updates its state with each article", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "filter-all").click();
  await openArticle(page, "A garden for every season");
  const inspector = page.getByRole("complementary", {
    name: "Article details",
  });
  const tab = control(inspector, "tab", "inspector-topics");
  await tab.click();
  await expect(
    inspector.getByRole("button", { name: topicTitle })
  ).toBeVisible();

  await openArticle(page, "Following the water");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(inspector.getByRole("status")).toHaveText("No similar Topics.");
  await expect(inspector.getByRole("button", { name: topicTitle })).toHaveCount(
    0
  );

  await openArticle(page, "Making room for a workshop");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(inspector.getByRole("status")).toHaveText(
    "Similar Topics are unavailable."
  );
});
