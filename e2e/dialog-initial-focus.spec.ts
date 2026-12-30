import {
  addFromSidebar,
  articleButton,
  control,
  expect,
  openArticle,
  selectFilter,
  shareAction,
  test,
  waitForCaptureReady,
} from "./fixtures";
import type { Locator, Page } from "@playwright/test";

const garden = "A garden for every season";

test.beforeEach(async ({ page }) => {
  await page.goto("/?scenario=favorite-destination");
  await waitForCaptureReady(page);
  await selectFilter(page, "all");
});

const dialog = (page: Page) => page.getByRole("dialog");
const folderRow = (page: Page) =>
  page.locator('[data-group-heading="personal"]');
const destination = (page: Page) =>
  control(page, "combobox", "favorite-location");

/** Choose an item in the context menu of a row. */
async function chooseFor(page: Page, row: Locator, item: string) {
  await row.click({ button: "right" });
  await control(page, "menuitem", item).click();
}

/** Typing must reach the field without a click. */
async function expectTyping(page: Page, field: Locator) {
  await expect(field).toBeFocused();
  await page.keyboard.type("abc");
  await expect(field).toHaveValue(/abc/);
}

async function openTags(page: Page) {
  await control(page, "button", "sidebar-tags-toggle").click();
  return control(page, "list", "sidebar-tags-list")
    .getByTestId("tag-row")
    .first();
}

for (const item of ["add-group", "rename-group"])
  test(`the menu of a folder opens its dialog with the title focused: ${item}`, async ({
    page,
  }) => {
    await chooseFor(page, folderRow(page), item);
    await expectTyping(page, control(page, "textbox", "group-title"));
  });

test("New Smart Folder opens with the name focused", async ({ page }) => {
  await addFromSidebar(page, "create-smart-folder");
  await expectTyping(page, control(page, "textbox", "smart-folder-name"));
});

test("Edit Smart Folder opens with the name focused", async ({ page }) => {
  const name = control(page, "textbox", "smart-folder-name");
  await addFromSidebar(page, "create-smart-folder");
  await name.fill("Fixture");
  await control(dialog(page), "button", "save").click();
  await expect(dialog(page)).toHaveCount(0);
  await chooseFor(
    page,
    page.locator('[data-target-title="Fixture"]'),
    "edit-smart-folder"
  );
  await expectTyping(page, name);
});

test("the menu of an article opens its favorite form with the destination focused", async ({
  page,
}) => {
  await chooseFor(page, articleButton(page, garden), "article-favorite");
  await expect(destination(page)).toBeFocused();
});

test("the menu of a Topic opens its favorite form with the destination focused", async ({
  page,
}) => {
  await control(page, "button", "sidebar-topics-toggle").click();
  const topics = control(page, "list", "sidebar-topics-list");
  await chooseFor(
    page,
    topics.getByRole("button").first(),
    "collection-favorite"
  );
  await expect(destination(page)).toBeFocused();
});

test("the menu of a Tag opens its favorite form with the destination focused", async ({
  page,
}) => {
  await chooseFor(page, await openTags(page), "tag-favorite");
  await expect(destination(page)).toBeFocused();
});

for (const [item, field] of [
  ["create-folder", "group-title"],
  ["add-topic", "topic-title"],
  ["add-feed", "feed-url"],
] as const)
  test(`the add menu opens its dialog with the first field focused: ${item}`, async ({
    page,
  }) => {
    await addFromSidebar(page, item);
    await expectTyping(page, control(page, "textbox", field));
  });

test("Edit Tag opens with the name focused", async ({ page }) => {
  await chooseFor(page, await openTags(page), "edit-tag");
  await expectTyping(page, dialog(page).getByRole("textbox").first());
});

test("Share opens the favorite form with the destination focused", async ({
  page,
}) => {
  await openArticle(page, garden);
  await shareAction(page, "favorite-toggle");
  await expect(destination(page)).toBeFocused();
});

test("canceling a dialog from the menu of a folder returns focus to its row", async ({
  page,
}) => {
  await chooseFor(page, folderRow(page), "rename-group");
  await control(dialog(page), "button", "cancel").click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(folderRow(page).locator(":focus")).toHaveCount(1);
});
