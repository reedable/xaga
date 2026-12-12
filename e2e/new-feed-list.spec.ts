import {
  test,
  expect,
  control,
  articleButton,
  waitForCaptureReady,
} from "./fixtures";
const additionalFeedUrl = "https://workshop.example/feed.xml";
const workshop = "Making room for a workshop";

async function addFeed(page: import("@playwright/test").Page) {
  await control(page, "button", "add-feed").click();
  const dialog = page.getByRole("dialog").filter({ hasText: "Add Feed" });
  await control(dialog, "textbox", "feed-url").fill(additionalFeedUrl);
  await control(dialog, "textbox", "collection-name").fill("A workshop");
  await control(dialog, "combobox", "shortcut-location").selectOption("root");
  await control(dialog, "button", "add").click();
  await expect(dialog).not.toBeVisible();
}

test("a new feed shows the articles Add Feed returned before the index has them", async ({
  page,
}) => {
  await page.goto("/?scenario=new-feed-unindexed");
  await waitForCaptureReady(page);

  await addFeed(page);

  await expect(articleButton(page, workshop)).toBeVisible();
  // Changing the filter reads the list as usual, and the index has no articles yet.
  await control(page, "button", "filter-all").click();
  await expect(articleButton(page, workshop)).toHaveCount(0);
});

test("a new feed lists the same articles as the index when it already has them", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);

  await addFeed(page);

  await control(page, "button", "filter-all").click();
  await expect(articleButton(page, workshop)).toBeVisible();
});
