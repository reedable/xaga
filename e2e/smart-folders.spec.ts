import {
  addFromSidebar,
  expectFilter,
  reader,
  selectFilter,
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

function folderFavorite(page: Page) {
  return control(page, "list", "sidebar-favorites-list").getByTestId(
    "smart-folder"
  );
}

async function openCreation(page: Page) {
  await addFromSidebar(page, "create-smart-folder");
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
  await folderFavorite(page).click({ button: "right" });
  await page.getByTestId(action).click();
}

test("creates, opens, edits, and removes a Smart Folder", async ({ page }) => {
  const dialog = await openCreation(page);
  await control(dialog, "button", "save").click();
  await expect(dialog).toBeHidden();

  await selectFilter(page, "unread");
  await folderFavorite(page).click();
  // Opening a collection never changes the filter.
  await expectFilter(page, "unread");
  await selectFilter(page, "all");
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  await expect(rows.first()).toBeVisible();
  const all = await rows.count();

  await folderAction(page, "edit-smart-folder");
  await chooseReadStatus(page, "read");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect.poll(() => rows.count()).toBeLessThan(all);

  await control(page, "button", "all-items").click();
  await expectFilter(page, "all");

  await folderFavorite(page).click();
  await folderAction(page, "remove-node");
  await control(page, "button", "confirm-delete").click();
  await expect(folderFavorite(page)).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toHaveAttribute(
    "aria-current",
    "true"
  );
});

async function chooseMatch(page: Page, field: string, value: string) {
  await page.locator(`input[name="${field}"][value="${value}"]`).check();
}

test("Topics and Tags match all or at least one of the selected", async ({
  page,
}) => {
  const list = page.getByTestId("entity-list-scroller");
  const rows = list.getByRole("button");
  // No fixture article is in both Topics or has both Tags.
  const garden = list.getByRole("button", {
    name: /^A garden for every season/,
  });
  const workshop = list.getByRole("button", {
    name: /^Making room for a workshop/,
  });
  for (const [field, matchField, first, second] of [
    ["topicIds", "topicMatch", "Everyday discoveries", "Making things"],
    ["tagIds", "tagMatch", "Outdoors", "Projects"],
  ]) {
    const dialog = await openCreation(page);
    await choose(page, field, first);
    await choose(page, field, second);
    await expect(
      page.locator(`input[name="${matchField}"][value="all"]`)
    ).toBeChecked();
    await control(dialog, "button", "save").click();
    await expect(dialog).toBeHidden();
    await folderFavorite(page).click();
    await selectFilter(page, "all");
    await expect(rows).toHaveCount(0);

    await folderAction(page, "edit-smart-folder");
    await chooseMatch(page, matchField, "any");
    await control(page.getByRole("dialog"), "button", "save").click();
    await expect(garden).toBeVisible();
    await expect(workshop).toBeVisible();

    // Reopening shows the saved choice.
    await folderAction(page, "edit-smart-folder");
    await expect(
      page.locator(`input[name="${matchField}"][value="any"]`)
    ).toBeChecked();
    await control(page.getByRole("dialog"), "button", "cancel").click();
    await folderAction(page, "remove-node");
    await control(page, "button", "confirm-delete").click();
    await expect(folderFavorite(page)).toHaveCount(0);
  }
});

test("Saved keeps uncolored tagged articles and annotations in a Smart Folder", async ({
  page,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderFavorite(page).click();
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

  await selectFilter(page, "saved");
  await expect(plain).toHaveCount(0);
  await expect(tagged).toBeVisible();
  await expect(annotation).toBeVisible();
});

test("deleting a referenced Tag removes it from the folder's criteria", async ({
  page,
}) => {
  const dialog = await openCreation(page);
  await choose(page, "tagIds", "Outdoors");
  await control(dialog, "button", "save").click();
  await folderFavorite(page).click();

  await control(page, "button", "sidebar-tags-toggle").click();
  const tags = control(page, "list", "sidebar-tags-list");
  await tags.getByTestId("tag-row").first().click({ button: "right" });
  await page.getByTestId("edit-tag").click();
  await page.getByTestId("delete-tag").click();
  const confirmation = page.getByRole("dialog");
  const impact = confirmation.getByTestId("smart-folder-impact");
  await expect(impact).toContainText(name);
  // The folder's only criterion is the Tag, so the folder will list everything.
  await expect(impact.getByTestId("smart-folder-emptied")).toContainText(name);
  await control(confirmation, "button", "confirm-delete").click();

  await expect(page.getByTestId("smart-folder-error")).toHaveCount(0);
  await control(page, "button", "sidebar-favorites-toggle").click();
  await expect(page.getByTestId("smart-folder-count-unavailable")).toHaveCount(
    0
  );
  await expect(page.getByTestId("missing-tag")).toHaveCount(0);

  await folderAction(page, "edit-smart-folder");
  await expect(
    page.getByTestId("smart-folder-tagIds").locator("[data-item-index]")
  ).toHaveCount(0);
});

test("Back opens an article beside All Items when its Smart Folder is removed", async ({
  page,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderFavorite(page).click();
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  await rows.first().click();
  await control(page, "button", "all-items").click();
  await selectFilter(page, "all");
  await rows.nth(1).click();
  await folderAction(page, "remove-node");
  await control(page, "button", "confirm-delete").click();

  // The article that the folder listed opens again, beside All Items.
  await page.goBack();
  await expect
    .poll(() => page.evaluate(() => window.history.state?.idx ?? 0))
    .toBe(1);
  await expect(page.getByTestId("all-items").first()).toHaveAttribute(
    "aria-current",
    "true"
  );
  await expect(reader(page).getByRole("heading", { level: 1 })).toBeVisible();
});

test("saved Back returns to the Smart Folder an article was opened from", async ({
  page,
  context,
}) => {
  await control(await openCreation(page), "button", "save").click();
  const settings = await context.newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();

  await folderFavorite(page).click();
  const rows = page.getByTestId("entity-list-scroller").getByRole("button");
  await rows.first().click();
  const heading = reader(page).getByRole("heading", { level: 1 });
  const first = await heading.textContent();
  await control(page, "button", "all-items").click();
  await selectFilter(page, "all");
  await rows.nth(3).click();
  await expect(heading).not.toHaveText(first!);
  await expect(folderFavorite(page)).not.toHaveAttribute("aria-current");

  await control(page, "button", "back").click();
  await expect(heading).toHaveText(first!);
  await expect(folderFavorite(page)).toHaveAttribute("aria-current", "true");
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
  await control(page, "button", "confirm-delete").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("turning off indexing leaves an open Smart Folder", async ({
  page,
  context,
}) => {
  await control(await openCreation(page), "button", "save").click();
  await folderFavorite(page).click();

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

test("the add menu also creates a Folder", async ({ page }) => {
  await addFromSidebar(page, "create-folder");
  await control(page, "textbox", "group-title").fill("Fixture parent");
  await control(page.getByRole("dialog"), "button", "save").click();
  await expect(
    page.getByRole("button", { name: "Fixture parent" }).first()
  ).toBeVisible();
});

test("the unread count follows reading status", async ({ page }) => {
  await control(await openCreation(page), "button", "save").click();
  await selectFilter(page, "unread");
  const row = folderFavorite(page).locator(
    "xpath=ancestor::*[.//*[@data-collection-count]][1]"
  );
  const count = row.locator("[data-collection-count]").first();
  await expect(count).toBeVisible();
  const before = await count.textContent();

  await folderFavorite(page).click();
  await page
    .getByTestId("entity-list-scroller")
    .getByRole("button")
    .first()
    .click();
  await expect.poll(() => count.textContent()).not.toBe(before);
});

test("a favorite's menu keeps its items as it fades out", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await control(await openCreation(page), "button", "save").click();
  await folderFavorite(page).click({ button: "right" });
  await expect(page.getByTestId("remove-node")).toBeVisible();
  const { open, fading } = await page.evaluate(async () => {
    const items = () =>
      [...document.querySelectorAll('[role="menuitem"]')]
        .map((item) => item.textContent)
        .join("|");
    const open = items();
    document.querySelector<HTMLElement>('[data-testid="remove-node"]')!.click();
    const fading: string[] = [];
    for (;;) {
      await new Promise(requestAnimationFrame);
      const now = items();
      if (!now) return { open, fading };
      fading.push(now);
    }
  });
  // At least one frame shows the closing menu, and none shows other items.
  expect(fading.length).toBeGreaterThan(0);
  expect(new Set(fading)).toEqual(new Set([open]));
  await expect(control(page, "button", "confirm-delete")).toBeVisible();
});

test("a chosen criterion can be removed with the pointer or the keyboard", async ({
  page,
}) => {
  await openCreation(page);
  const tokens = page
    .getByTestId("smart-folder-tagIds")
    .locator("[data-item-index]");
  await choose(page, "tagIds", "Outdoors");
  await tokens.getByRole("button").click();
  await expect(tokens).toHaveCount(0);

  await choose(page, "tagIds", "Outdoors");
  await page.keyboard.press("ArrowLeft");
  await expect(tokens).toBeFocused();
  await page.keyboard.press("Backspace");
  await expect(tokens).toHaveCount(0);
});
