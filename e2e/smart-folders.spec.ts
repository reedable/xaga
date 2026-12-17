import {
  control,
  expect,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";
import type { Page } from "@playwright/test";

const name = "Fixture folder";

test.beforeEach(async ({ page }) => {
  await startCapture(page);
});

function folderShortcut(page: Page) {
  return control(page, "list", "sidebar-shortcuts-list").getByTestId(
    "smart-folder"
  );
}

async function openCreation(page: Page) {
  await control(page, "button", "add-shortcut-group").click();
  await page.getByTestId("create-smart-folder").click();
  const dialog = page.getByRole("dialog");
  await dialog.locator('input[name="smart-folder-name"]').fill(name);
  return dialog;
}

/** Choose a suggestion, by its fixture name, in a chip control. */
async function choose(page: Page, field: string, title: string) {
  const control = page.getByTestId(`smart-folder-${field}`);
  await control.getByRole("combobox").click();
  await page.getByRole("option", { name: title, exact: true }).click();
  await expect(
    control.locator("[data-item-index]").filter({ hasText: title })
  ).toBeVisible();
}

async function chooseReadStatus(page: Page, value: string) {
  await page.locator(`input[name="read-status"][value="${value}"]`).check();
}

async function folderAction(page: Page, action: string) {
  const row = folderShortcut(page).locator(
    "xpath=ancestor::*[.//*[@data-testid='shortcut-actions']][1]"
  );
  await row.hover();
  await row.getByTestId("shortcut-actions").click();
  await page.getByTestId(action).click();
}

test("creates, opens, edits, and removes a Smart Folder", async ({ page }) => {
  const dialog = await openCreation(page);
  await control(dialog, "button", "save").click();
  await expect(dialog).toBeHidden();

  const savedFilter = control(page, "button", "filter-unread");
  await expect(savedFilter).toHaveAttribute("aria-pressed", "true");
  await folderShortcut(page).click();
  await expect(control(page, "button", "filter-all")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  await expect(rows.first()).toBeVisible();
  const all = await rows.count();

  await folderAction(page, "edit-smart-folder");
  await chooseReadStatus(page, "read");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect.poll(() => rows.count()).toBeLessThan(all);

  await control(page, "button", "all-items").click();
  await expect(savedFilter).toHaveAttribute("aria-pressed", "true");

  await folderShortcut(page).click();
  await folderAction(page, "remove-node");
  await expect(folderShortcut(page)).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("Saved keeps uncolored tagged articles and annotations in a Smart Folder", async ({
  page,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderShortcut(page).click();
  const list = page.getByTestId("entity-list-scroller");
  const tagged = list.getByRole("button", {
    name: /^A garden for every season/,
  });
  const plain = list.getByRole("button", {
    name: /^Following the water/,
  });
  const annotation = list.getByRole("button", {
    name: /^Begin with one question/,
  });
  await expect(plain).toBeVisible();

  await control(page, "button", "filter-saved").click();
  await expect(plain).toHaveCount(0);
  await expect(tagged).toBeVisible();
  await expect(annotation).toBeVisible();
});

test("deleting a referenced Tag names the folder and leaves it in Error", async ({
  page,
}) => {
  const dialog = await openCreation(page);
  await choose(page, "tagIds", "Outdoors");
  await control(dialog, "button", "save").click();
  await folderShortcut(page).click();

  await control(page, "button", "sidebar-tags-toggle").click();
  const tags = control(page, "list", "sidebar-tags-list");
  await tags.locator("[data-tag-action]").first().click();
  await page.getByTestId("delete-tag").click();
  const confirmation = page.getByRole("dialog");
  const impact = confirmation.getByTestId("smart-folder-impact");
  await expect(impact).toContainText(name);
  await control(confirmation, "button", "delete").click();

  await expect(page.getByTestId("smart-folder-error")).toBeVisible();
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  await expect(
    page.getByTestId("smart-folder-count-unavailable")
  ).toBeVisible();
  await expect(page.getByTestId("missing-tag")).toContainText("outdoors");

  await folderAction(page, "edit-smart-folder");
  // The deleted Tag is an unavailable chip, not a suggestion. Backspace removes it.
  const tagControl = page.getByTestId("smart-folder-tagIds");
  await expect(tagControl.locator("[data-item-index]")).toHaveCount(1);
  await tagControl.getByRole("combobox").press("Backspace");
  await expect(tagControl.locator("[data-item-index]")).toHaveCount(0);
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByTestId("smart-folder-error")).toHaveCount(0);
  await expect(page.getByTestId("smart-folder-count-unavailable")).toHaveCount(
    0
  );
});

test("Back skips a history entry for a removed Smart Folder", async ({
  page,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderShortcut(page).click();
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  await rows.first().click();
  await control(page, "button", "all-items").click();
  await control(page, "button", "filter-all").click();
  await rows.nth(1).click();
  await folderAction(page, "remove-node");

  await page.goBack();
  await expect
    .poll(() => page.evaluate(() => window.history.state?.idx ?? 0))
    .toBe(0);
});

test("deleting a referenced Topic warns before removing it", async ({
  page,
}) => {
  const dialog = await openCreation(page);
  await choose(page, "topicIds", "Everyday discoveries");
  await control(dialog, "button", "save").click();

  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  await control(page, "button", "edit-collection").click();
  await control(page.getByRole("dialog"), "button", "delete").click();
  await expect(page.getByTestId("smart-folder-impact")).toContainText(name);
  await control(page, "button", "confirm-delete-topic").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("turning off indexing leaves an open Smart Folder", async ({
  page,
  context,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderShortcut(page).click();

  const settings = await context.newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await settings.locator('input[name="document-indexing"]').uncheck();

  await expect(page.getByTestId("smart-folder")).toHaveCount(0);
  await expect(page.getByTestId("all-items").first()).toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("the Shortcuts header also creates a Folder", async ({ page }) => {
  await control(page, "button", "add-shortcut-group").click();
  await page.getByTestId("create-folder").click();
  await control(page, "textbox", "group-title").fill("Fixture parent");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(
    page.getByRole("button", { name: "Fixture parent" }).first()
  ).toBeVisible();
});

test("the unread count follows reading status", async ({ page }) => {
  await control(await openCreation(page), "button", "save").click();
  const row = folderShortcut(page).locator(
    "xpath=ancestor::*[.//*[@data-unread-count]][1]"
  );
  const count = row.locator("[data-unread-count]").first();
  await expect(count).toBeVisible();
  const before = await count.textContent();

  await folderShortcut(page).click();
  await page
    .getByTestId("entity-list-scroller")
    .getByRole("button")
    .first()
    .click();
  await expect.poll(() => count.textContent()).not.toBe(before);
});
