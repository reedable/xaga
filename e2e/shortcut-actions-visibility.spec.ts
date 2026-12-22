import {
  selectFilter,
  waitForCaptureReady,
  control,
  expect,
  test,
} from "./fixtures";
import type { Locator, Page } from "@playwright/test";

const away = (page: Page) => page.mouse.move(1000, 400);
const folderRow = (page: Page) =>
  page.locator('[data-group-heading="research"]');
const shortcutRow = (page: Page) =>
  page.locator("[data-target-title]:not([data-group-heading])").first();

async function start(page: Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/?scenario=sidebar-sticky");
  await waitForCaptureReady(page);
  // Collections show a count only under Unread or Saved.
  await selectFilter(page, "unread");
  await expect(folderRow(page)).toBeVisible();
}

function parts(row: Locator) {
  return {
    count: row.locator("[data-collection-count]").locator(".."),
    primary: row.locator('a, [role="button"], button').first(),
  };
}

const menu = (page: Page) => page.getByRole("menu");

for (const [kind, rowOf] of [
  ["folder", folderRow],
  ["shortcut", shortcutRow],
] as const) {
  test(`a ${kind} row has no actions button, keeps its count on hover, and opens a context menu`, async ({
    page,
  }) => {
    await start(page);
    const row = rowOf(page);
    // Measure where the row stays: hovering scrolls an off-screen row into view.
    await row.scrollIntoViewIfNeeded();
    await expect(row).toBeVisible();
    const { count, primary } = parts(row);
    await expect(count).toBeVisible();
    const space = await count.boundingBox();
    const expanded = await primary.getAttribute("aria-expanded");

    await row.hover();
    await expect(count).toHaveCSS("opacity", "1");
    expect(await count.boundingBox()).toEqual(space);
    await expect(
      page.getByRole("button", {
        name: /^(Folder|Favorite) actions|^Actions for/,
      })
    ).toHaveCount(0);

    // A secondary click opens the menu without selecting or toggling the row.
    await primary.click({ button: "right" });
    await expect(menu(page)).toBeVisible();
    await expect(primary).not.toHaveAttribute("aria-current", /.*/);
    if (expanded !== null)
      await expect(primary).toHaveAttribute("aria-expanded", expanded);
    await page.keyboard.press("Escape");
    await expect(menu(page)).toHaveCount(0);
    await expect(primary).toBeFocused();

    // The context-menu key opens it for the focused row.
    await away(page);
    await primary.focus();
    await page.keyboard.press("ContextMenu");
    await expect(menu(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu(page)).toHaveCount(0);
    await expect(primary).toBeFocused();

    // An outside click closes it and returns focus to the row.
    await primary.click({ button: "right" });
    await expect(menu(page)).toBeVisible();
    await page.mouse.click(1000, 400);
    await expect(menu(page)).toHaveCount(0);
    await expect(primary).toBeFocused();
  });
}

test("tag actions replace the count on hover", async ({ page }, testInfo) => {
  await start(page);
  await control(page, "button", "sidebar-tags-toggle").click();
  const tag = control(page, "button", "tag-row", true).first();
  const row = tag.locator(
    'xpath=ancestor::div[contains(@class,"TagActionRow")]'
  );
  const actions = row.locator("[data-tag-action]");
  const count = row.locator("[data-collection-count]").locator("..");
  const feedEdge = async () => {
    const box = (await row.locator("[data-collection-count]").boundingBox())!;
    return box.x + box.width;
  };
  await away(page);
  await expect(actions).toHaveCSS("opacity", "0");
  await expect(count).toHaveCSS("opacity", "1");
  // The count ends where every other collection's count ends.
  const allItems = (await control(page, "button", "all-items")
    .locator("xpath=..")
    .locator("[data-collection-count]")
    .boundingBox())!;
  expect(await feedEdge()).toBeCloseTo(allItems.x + allItems.width, 0);

  await row.hover();
  await testInfo.attach("tag-actions-hover", {
    body: await page.locator("#sidebar-column").screenshot({
      path: testInfo.outputPath("tag-actions-hover.png"),
    }),
    contentType: "image/png",
  });
  await expect(actions).toHaveCSS("opacity", "1");
  await expect(count).toHaveCSS("opacity", "0");

  // A selected, focused tag keeps its count.
  await tag.click();
  await away(page);
  await expect(actions).toHaveCSS("opacity", "0");
  await expect(count).toHaveCSS("opacity", "1");

  await page.keyboard.press("Tab");
  await expect(actions).toBeFocused();
  await expect(actions).toHaveCSS("opacity", "1");
  await expect(count).toHaveCSS("opacity", "0");

  await page.keyboard.press("Enter");
  await expect(page.getByRole("menu")).toBeVisible();
  await away(page);
  await expect(count).toHaveCSS("opacity", "0");
  await expect(actions).toHaveCSS("opacity", "1");
});

for (const [section, name] of [
  ["topics", "Everyday discoveries"],
  ["feeds", "Field notes"],
  ["sites", "fieldnotes.example"],
] as const) {
  test(`${section} rows offer Edit and Shortcut from a context menu`, async ({
    page,
  }) => {
    await page.goto("/");
    await waitForCaptureReady(page);
    await control(page, "button", `sidebar-${section}-toggle`).click();
    const list = control(page, "list", `sidebar-${section}-list`, true);
    const row = list.getByRole("button", { name, exact: true });
    await expect(page.getByLabel(`Actions for ${name}`)).toHaveCount(0);

    // Cancelling either dialog returns focus to the row, whether the menu
    // opened by pointer or by keyboard.
    for (const [index, item] of [
      "edit-row-collection",
      "collection-shortcut",
    ].entries()) {
      if (index) {
        await row.focus();
        await page.keyboard.press("ContextMenu");
      } else await row.click({ button: "right" });
      await expect(page.getByRole("menuitem")).toHaveCount(2);
      await control(page, "menuitem", item).click();
      const dialog = page.getByRole("dialog");
      await expect(dialog).toBeVisible();
      await control(dialog, "button", "cancel").click();
      await expect(dialog).toHaveCount(0);
      await expect(row).toBeFocused();
    }

    // A saved shortcut appears under Shortcuts.
    await control(page, "button", "sidebar-shortcuts-toggle").click();
    const shortcut = control(page, "list", "sidebar-shortcuts-list").getByRole(
      "button",
      { name, exact: true }
    );
    const pinned = await shortcut.count();
    await control(page, "button", `sidebar-${section}-toggle`).click();
    await row.click({ button: "right" });
    await control(page, "menuitem", "collection-shortcut").click();
    await page
      .getByTestId("shortcut-location")
      .selectOption(pinned ? "none" : "root");
    await control(page, "button", "save-shortcut").click();
    await control(page, "button", "sidebar-shortcuts-toggle").click();
    await expect(shortcut).toHaveCount(pinned ? 0 : 1);
  });
}

for (const [section, name, label] of [
  ["topics", "Everyday discoveries", "Edit Topic"],
  ["feeds", "Field notes", "Edit Feed"],
  ["sites", "fieldnotes.example", "Edit Site"],
] as const) {
  test(`a ${section} shortcut menu offers ${label}`, async ({ page }) => {
    await page.goto("/");
    await waitForCaptureReady(page);
    const shortcuts = control(page, "list", "sidebar-shortcuts-list", true);
    const shortcut = shortcuts.getByRole("button", { name, exact: true });
    // Add the shortcut from the collection's own row when it is not there.
    if (!(await shortcut.count())) {
      await control(page, "button", `sidebar-${section}-toggle`).click();
      const list = control(page, "list", `sidebar-${section}-list`);
      await list
        .getByRole("button", { name, exact: true })
        .click({ button: "right" });
      await control(page, "menuitem", "collection-shortcut").click();
      await page.getByTestId("shortcut-location").selectOption("root");
      await control(page, "button", "save-shortcut").click();
      await control(page, "button", "sidebar-shortcuts-toggle").click();
    }

    await shortcut.click({ button: "right" });
    const edit = control(page, "menuitem", "edit-shortcut-target");
    await expect(edit).toHaveText(label);
    await expect(control(page, "menuitem", "move-shortcut")).toBeVisible();
    await expect(control(page, "menuitem", "remove-node")).toBeVisible();
    await edit.click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await control(dialog, "button", "cancel").click();
    await expect(dialog).toHaveCount(0);
    await expect(shortcut).toBeFocused();
  });
}
