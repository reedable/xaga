import {
  addFromSidebar,
  control,
  expect,
  openArticle,
  reader,
  setSidebarVisible,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";
import type { Page } from "@playwright/test";

const tagRow = (page: Page, name: string) =>
  control(page, "list", "sidebar-tags-list")
    .getByTestId("tag-row")
    .filter({ hasText: name });
const favorites = (page: Page) =>
  control(page, "list", "sidebar-favorites-list");
const destination = (page: Page) =>
  control(page.getByRole("dialog"), "combobox", "favorite-location");
const group = (page: Page, id: string) =>
  page.locator(`[data-favorite-group="${id}"]`);

async function start(page: Page) {
  await startCapture(page, "light", "favorite-destination");
}

/** Select a Tag in the Sidebar, then hide it so only the Edit button remains. */
async function editTagWithoutSidebar(page: Page, name: string) {
  await control(page, "button", "sidebar-tags-toggle").click();
  await tagRow(page, name).click();
  await setSidebarVisible(page, false);
  await control(page, "button", "edit-collection").click();
}

test("a Tag list's Edit button renames a Tag with the Sidebar hidden", async ({
  page,
}) => {
  await start(page);
  await editTagWithoutSidebar(page, "Projects");
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Tag name").fill("Plans");
  await control(dialog, "button", "rename").click();
  await expect(dialog).toHaveCount(0);
  await expect(control(page, "button", "edit-collection")).toBeFocused();
  await setSidebarVisible(page, true);
  await expect(tagRow(page, "Plans")).toBeVisible();
  await expect(tagRow(page, "Projects")).toHaveCount(0);
});

test("a Tag list's Edit button merges a Tag into the one its new name collides with", async ({
  page,
}) => {
  await start(page);
  await editTagWithoutSidebar(page, "Projects");
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Tag name").fill("Outdoors");
  await control(dialog, "button", "rename").focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toContainText("Merge Tags?");
  const merge = control(dialog, "button", "merge");
  await expect(merge).toBeEnabled();
  // Return does not confirm, even from the button that opened the question.
  await expect(merge).not.toBeFocused();
  await page.keyboard.press("Enter");
  await expect(merge).toBeEnabled();
  await control(dialog, "button", "merge").click();
  await expect(dialog).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(tagRow(page, "Outdoors")).toBeVisible();
  await expect(tagRow(page, "Projects")).toHaveCount(0);
});

test("a Tag list's Edit button deletes a Tag after confirmation", async ({
  page,
}) => {
  await start(page);
  await editTagWithoutSidebar(page, "Projects");
  await control(page.getByRole("dialog"), "button", "delete-tag").click();
  const confirmation = page.getByRole("dialog");
  await expect(control(confirmation, "button", "confirm-delete")).toBeVisible();
  await control(confirmation, "button", "cancel").click();
  await expect(confirmation).toHaveCount(0);
  await control(page, "button", "edit-collection").click();
  await control(page.getByRole("dialog"), "button", "delete-tag").click();
  await control(page.getByRole("dialog"), "button", "confirm-delete").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(tagRow(page, "Projects")).toHaveCount(0);
  await expect(tagRow(page, "Outdoors")).toBeVisible();
});

test("a Tag list's Edit button sets and removes the Tag's favorite", async ({
  page,
}) => {
  await start(page);
  await editTagWithoutSidebar(page, "Outdoors");
  await expect(destination(page)).toHaveValue("none");
  await destination(page).selectOption("group:notes-one");
  await control(page.getByRole("dialog"), "button", "rename").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(
    group(page, "notes-one").getByRole("button", {
      name: "Outdoors",
      exact: true,
      includeHidden: true,
    })
  ).toHaveCount(1);
  await setSidebarVisible(page, false);
  await control(page, "button", "edit-collection").click();
  await expect(destination(page)).toHaveValue("group:notes-one");
  await destination(page).selectOption("none");
  await control(page.getByRole("dialog"), "button", "rename").click();
  await setSidebarVisible(page, true);
  await expect(
    group(page, "notes-one").getByRole("button", {
      name: "Outdoors",
      exact: true,
      includeHidden: true,
    })
  ).toHaveCount(0);
});

test("a Tag list's Edit button exports the Tag's articles with the keyboard", async ({
  page,
}) => {
  await start(page);
  await editTagWithoutSidebar(page, "Outdoors");
  const dialog = page.getByRole("dialog");
  const exportArticles = control(dialog, "button", "export-tag");
  await expect(exportArticles).toHaveAccessibleName("Export Articles…");
  await expect(exportArticles).toHaveAccessibleDescription(
    /links to the articles/
  );
  await dialog.getByLabel("Tag name").press("Tab");
  await expect(exportArticles).toBeFocused();
  await exportArticles.press("Enter");
  // Export leaves the form open and reports nothing when it succeeds.
  await expect(dialog.getByLabel("Tag name")).toHaveValue("Outdoors");
  await expect(page.getByRole("alert", { includeHidden: true })).toHaveCount(0);
});

test("exporting a Tag that only an annotation has says why no file was saved", async ({
  page,
}) => {
  await start(page);
  await openArticle(page, "A garden for every season");
  await reader(page).locator("article p").first().click({ clickCount: 3 });
  await control(page, "button", "violet").click();
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-tags").click();
  await control(drawer, "textbox", "tag-search").fill("Passages");
  await control(drawer, "button", "create-tag").click();
  await expect(
    drawer.getByRole("button", { name: "Passages", exact: true })
  ).toHaveAttribute("aria-pressed", "true");
  await control(drawer, "button", "close-details").click();
  await editTagWithoutSidebar(page, "Passages");
  await control(page.getByRole("dialog"), "button", "export-tag").click();
  // The open dialog hides the rest of the window from the accessibility tree.
  await expect(page.getByRole("alert", { includeHidden: true })).toContainText(
    "No articles have this tag"
  );
});

test("a Smart Folder's Edit button moves it within Favorites and deletes it with the Sidebar hidden", async ({
  page,
}) => {
  await start(page);
  await addFromSidebar(page, "create-smart-folder");
  const dialog = page.getByRole("dialog");
  await dialog
    .locator('input[name="smart-folder-name"]')
    .fill("Fixture folder");
  await control(dialog, "button", "save").click();
  await expect(dialog).toBeHidden();
  const folder = favorites(page).getByTestId("smart-folder");
  await folder.click();
  await setSidebarVisible(page, false);

  await control(page, "button", "edit-collection").click();
  // A Smart Folder exists only in Favorites, so there is no "No Favorite".
  await expect(destination(page)).toHaveValue("root");
  await expect(destination(page).locator('option[value="none"]')).toHaveCount(
    0
  );
  await destination(page).selectOption("group:notes-one");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(
    group(page, "notes-one").getByTestId("smart-folder")
  ).toHaveCount(1);

  await setSidebarVisible(page, false);
  await control(page, "button", "edit-collection").click();
  await expect(destination(page)).toHaveValue("group:notes-one");
  await control(page.getByRole("dialog"), "button", "delete").click();
  await control(page, "button", "confirm-delete").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(favorites(page).getByTestId("smart-folder")).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("a History Collection's Edit button adds and removes its favorite with the Sidebar hidden", async ({
  page,
}) => {
  await start(page);
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();
  await control(page, "button", "sidebar-history-toggle").click();
  await control(page, "button", "history:today").click();
  await setSidebarVisible(page, false);

  const favorite = () =>
    group(page, "notes-one").getByRole("button", {
      name: "Today",
      exact: true,
      includeHidden: true,
    });
  await control(page, "button", "edit-collection").click();
  await expect(destination(page)).toHaveValue("none");
  await destination(page).selectOption("group:notes-one");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(favorite()).toHaveCount(1);

  await setSidebarVisible(page, false);
  await control(page, "button", "edit-collection").click();
  await expect(destination(page)).toHaveValue("group:notes-one");
  await destination(page).selectOption("none");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setSidebarVisible(page, true);
  await expect(favorite()).toHaveCount(0);
});

test("a History Collection's favorite is removed from the keyboard", async ({
  page,
}) => {
  await start(page);
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();
  await control(page, "button", "sidebar-history-toggle").click();
  await control(page, "button", "history:today").click();
  await control(page, "button", "edit-collection").focus();
  await page.keyboard.press("Enter");
  await destination(page).selectOption("root");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await control(page, "button", "edit-collection").focus();
  await page.keyboard.press("Enter");
  const remove = control(page.getByRole("dialog"), "button", "remove-favorite");
  await expect(remove).toBeVisible();
  await remove.focus();
  await page.keyboard.press("Enter");
  await expect(destination(page)).toHaveValue("none");
  await expect(destination(page)).toBeFocused();
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await control(page, "button", "edit-collection").focus();
  await page.keyboard.press("Enter");
  await expect(destination(page)).toHaveValue("none");
  await expect(
    control(page.getByRole("dialog"), "button", "remove-favorite")
  ).toHaveCount(0);
});

test("the Edit button is named after the dialog it opens", async ({ page }) => {
  await start(page);
  const edit = control(page, "button", "edit-collection");
  let previous = "";
  for (const section of ["topics", "feeds", "sites", "tags"]) {
    await control(page, "button", `sidebar-${section}-toggle`).click();
    await control(page, "list", `sidebar-${section}-list`)
      .getByRole("button")
      .first()
      .click();
    // Wait for the list to change to this collection.
    await expect(edit).not.toHaveAttribute("title", previous);
    previous = (await edit.getAttribute("title"))!;
    expect(previous).toMatch(/…$/);
    await edit.click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByRole("heading").first()).toHaveText(
      previous.slice(0, -1)
    );
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
  }
});
