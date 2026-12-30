import {
  addFromSidebar,
  control,
  expect,
  selectFilter,
  test,
  waitForCaptureReady,
} from "./fixtures";
import type { Page } from "@playwright/test";

const name = "Fixture smart folder";

const folder = (page: Page, id: string) =>
  page.locator(`[data-favorite-group="${id}"]`);
const folderButton = (page: Page, id: string) =>
  page.locator(`[data-group-heading="${id}"]`).locator("[aria-expanded]");
const smartFolder = (page: Page) =>
  control(page, "list", "sidebar-favorites-list").locator(
    `[data-target-title="${name}"]`
  );
/** The ID of the folder that directly holds the Smart Folder, or null at the top level. */
const parentFolder = (page: Page) =>
  smartFolder(page).evaluate(
    (row) =>
      row
        .closest("[data-favorite-group]")
        ?.getAttribute("data-favorite-group") ?? null
  );

/** Work holds Notes (`notes-one`). Personal is empty. */
test.beforeEach(async ({ page }) => {
  await page.goto("/?scenario=favorite-destination");
  await waitForCaptureReady(page);
  await selectFilter(page, "all");
  await expect(folderButton(page, "work")).toBeVisible();
});

async function openFromFolder(page: Page, id: string) {
  await folderButton(page, id).click({ button: "right" });
  const item = control(page, "menuitem", "add-smart-folder");
  await expect(item).toBeVisible();
  await item.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.locator('input[name="smart-folder-name"]')).toBeVisible();
  return dialog;
}

async function create(page: Page) {
  const dialog = page.getByRole("dialog");
  await dialog.locator('input[name="smart-folder-name"]').fill(name);
  await control(dialog, "button", "save").click();
  await expect(dialog).toHaveCount(0);
}

test("the menu of a folder offers New Smart Folder after New Folder", async ({
  page,
}) => {
  await folderButton(page, "work").click({ button: "right" });
  const items = page.getByRole("menuitem");
  await expect(items.nth(0)).toHaveAttribute("data-testid", "add-group");
  await expect(items.nth(1)).toHaveAttribute("data-testid", "add-smart-folder");
  await expect(items.nth(1)).toHaveText("New Smart Folder…");
});

for (const id of ["personal", "notes-one"])
  test(`the menu of a folder creates a Smart Folder in it: ${id}`, async ({
    page,
  }) => {
    await openFromFolder(page, id);
    await create(page);
    await expect(smartFolder(page)).toHaveCount(1);
    await expect(smartFolder(page)).toBeVisible();
    expect(await parentFolder(page)).toBe(id);
  });

test("a collapsed folder expands to show its new Smart Folder", async ({
  page,
}) => {
  const button = folderButton(page, "personal");
  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await openFromFolder(page, "personal");
  await create(page);
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(smartFolder(page)).toBeVisible();
});

test("canceling creates nothing, and the next Smart Folder from the add menu is at the top level", async ({
  page,
}) => {
  const button = folderButton(page, "personal");
  await button.click();
  const dialog = await openFromFolder(page, "personal");
  await control(dialog, "button", "cancel").click();
  await expect(dialog).toHaveCount(0);
  await expect(smartFolder(page)).toHaveCount(0);
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(button).toBeFocused();

  await addFromSidebar(page, "create-smart-folder");
  await create(page);
  await expect(smartFolder(page)).toHaveCount(1);
  expect(await parentFolder(page)).toBeNull();
});

test("the add menu creates a Smart Folder at the top level", async ({
  page,
}) => {
  await addFromSidebar(page, "create-smart-folder");
  await create(page);
  await expect(smartFolder(page)).toHaveCount(1);
  expect(await parentFolder(page)).toBeNull();
});

test("the menu of a folder still creates a folder in it", async ({ page }) => {
  await folderButton(page, "personal").click({ button: "right" });
  await control(page, "menuitem", "add-group").click();
  await control(page, "textbox", "group-title").fill("Fixture subfolder");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    folder(page, "personal").locator('[data-target-title="Fixture subfolder"]')
  ).toBeVisible();
});

test("the menu of a Smart Folder does not offer New Smart Folder", async ({
  page,
}) => {
  await addFromSidebar(page, "create-smart-folder");
  await create(page);
  await smartFolder(page).click({ button: "right" });
  await expect(control(page, "menuitem", "edit-smart-folder")).toBeVisible();
  await expect(control(page, "menuitem", "add-smart-folder")).toHaveCount(0);
});
