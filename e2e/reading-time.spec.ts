import {
  selectFilter,
  control,
  expect,
  openArticle,
  reader,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";
const wood = "Making room for a workshop";

test("Reader estimates only visible article text and updates when the body changes", async ({
  page,
}) => {
  await page.goto("/?scenario=reading-time");
  const estimate = reader(page).locator(
    "body > header > p.xaga-reading-time > time"
  );
  await openArticle(page, garden);
  await expect(estimate).toBeVisible();
  await expect(estimate).toHaveAttribute("datetime", "PT1M");

  await control(page.getByTestId("article-pane"), "button", "refresh").click();
  await expect(estimate).toHaveAttribute("datetime", "PT2M");

  await openArticle(page, water);
  await expect(estimate).toHaveAttribute("datetime", "PT3M");

  await selectFilter(page, "all");
  await openArticle(page, wood);
  await expect(reader(page).locator("article img")).toBeVisible();
  await expect(estimate).toHaveCount(0);
});

test("Summary omits the estimate even when an article body is saved", async ({
  page,
}) => {
  await page.goto("/?scenario=reading-time-summary");
  await openArticle(page, garden);
  await expect(reader(page).locator("article")).toContainText(
    "Small observations, practical ideas, and time to explore."
  );
  await expect(
    reader(page).locator("body > header > p.xaga-reading-time > time")
  ).toHaveCount(0);
});
