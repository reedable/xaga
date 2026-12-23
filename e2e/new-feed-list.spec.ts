import {
  addFromSidebar,
  selectFilter,
  test,
  expect,
  control,
  articleButton,
  waitForCaptureReady,
} from "./fixtures";
const additionalFeedUrl = "https://workshop.example/feed.xml";
const workshop = "Making room for a workshop";

async function addFeed(page: import("@playwright/test").Page) {
  await addFromSidebar(page, "add-feed");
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
  // Changing the filter reads the index, which has no articles yet, so the saved
  // articles keep filling in for it.
  await selectFilter(page, "all");
  await expect(articleButton(page, workshop)).toBeVisible();
});

test("a new feed lists the same articles as the index when it already has them", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);

  await addFeed(page);

  await selectFilter(page, "all");
  await expect(articleButton(page, workshop)).toBeVisible();
});

async function leaveAndReturn(page: import("@playwright/test").Page) {
  await control(page, "button", "all-items").click();
  await page
    .getByRole("button", { name: "A workshop", exact: true })
    .first()
    .click();
}

test("a new feed keeps its returned articles after the user leaves it until the index has them", async ({
  page,
}) => {
  await page.goto("/?scenario=new-feed-unindexed");
  await waitForCaptureReady(page);
  await addFeed(page);
  await expect(articleButton(page, workshop)).toBeVisible();

  await leaveAndReturn(page);

  await expect(articleButton(page, workshop)).toBeVisible();
});

test("a new feed reads the index once it has every returned article", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  await addFeed(page);
  await expect(articleButton(page, workshop)).toBeVisible();

  await leaveAndReturn(page);

  // The index has the article, and it is read there, so the Unread list omits it.
  await selectFilter(page, "unread");
  await expect(articleButton(page, workshop)).toHaveCount(0);
  await selectFilter(page, "all");
  await expect(articleButton(page, workshop)).toBeVisible();
});
