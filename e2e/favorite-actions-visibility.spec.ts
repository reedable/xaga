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
const favoriteRow = (page: Page) =>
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
  ["favorite", favoriteRow],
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

test("a tag row has no actions button, keeps its count on hover, and opens a context menu", async ({
  page,
}) => {
  await start(page);
  await control(page, "button", "sidebar-tags-toggle").click();
  const tag = control(page, "button", "tag-row", true).first();
  const row = tag.locator("xpath=..");
  const count = row.locator("[data-collection-count]").locator("..");
  await away(page);
  await expect(count).toHaveCSS("opacity", "1");
  // The count ends where every other collection's count ends.
  const edge = async (locator: Locator) => {
    const box = (await locator.boundingBox())!;
    return box.x + box.width;
  };
  const allItems = control(page, "button", "all-items")
    .locator("xpath=..")
    .locator("[data-collection-count]");
  expect(await edge(row.locator("[data-collection-count]"))).toBeCloseTo(
    await edge(allItems),
    0
  );

  await row.hover();
  await expect(count).toHaveCSS("opacity", "1");
  await expect(page.getByRole("button", { name: /^Actions for/ })).toHaveCount(
    0
  );

  // A secondary click opens the menu without selecting the tag.
  await tag.click({ button: "right" });
  await expect(menu(page)).toBeVisible();
  await expect(tag).not.toHaveAttribute("aria-current", /.*/);
  await page.keyboard.press("Escape");
  await expect(menu(page)).toHaveCount(0);
  await expect(tag).toBeFocused();

  await away(page);
  await tag.focus();
  await page.keyboard.press("ContextMenu");
  await expect(menu(page)).toBeVisible();
  await expect(page.getByRole("menuitem")).toHaveCount(2);
  await page.mouse.click(1000, 400);
  await expect(menu(page)).toHaveCount(0);
  await expect(tag).toBeFocused();
});

for (const [section, name] of [
  ["topics", "Everyday discoveries"],
  ["feeds", "Field notes"],
  ["sites", "fieldnotes.example"],
] as const) {
  test(`${section} rows offer Edit and Favorites from a context menu`, async ({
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
      "collection-favorite",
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

    // A saved favorite appears under Favorites.
    await control(page, "button", "sidebar-favorites-toggle").click();
    const favorite = control(page, "list", "sidebar-favorites-list").getByRole(
      "button",
      { name, exact: true }
    );
    const favorited = await favorite.count();
    await control(page, "button", `sidebar-${section}-toggle`).click();
    await row.click({ button: "right" });
    await control(page, "menuitem", "collection-favorite").click();
    await page
      .getByTestId("favorite-location")
      .selectOption(favorited ? "none" : "root");
    await control(page, "button", "save-favorite").click();
    await control(page, "button", "sidebar-favorites-toggle").click();
    await expect(favorite).toHaveCount(favorited ? 0 : 1);
  });
}

for (const [section, name, label] of [
  ["topics", "Everyday discoveries", "Edit Topic…"],
  ["feeds", "Field notes", "Edit Feed…"],
  ["sites", "fieldnotes.example", "Site Settings…"],
] as const) {
  test(`a ${section} favorite menu offers ${label}`, async ({ page }) => {
    await page.goto("/");
    await waitForCaptureReady(page);
    const favorites = control(page, "list", "sidebar-favorites-list", true);
    const favorite = favorites.getByRole("button", { name, exact: true });
    // Add the favorite from the collection's own row when it is not there.
    if (!(await favorite.count())) {
      await control(page, "button", `sidebar-${section}-toggle`).click();
      const list = control(page, "list", `sidebar-${section}-list`);
      await list
        .getByRole("button", { name, exact: true })
        .click({ button: "right" });
      await control(page, "menuitem", "collection-favorite").click();
      await page.getByTestId("favorite-location").selectOption("root");
      await control(page, "button", "save-favorite").click();
      await control(page, "button", "sidebar-favorites-toggle").click();
    }

    await favorite.click({ button: "right" });
    const edit = control(page, "menuitem", "edit-favorite-target");
    await expect(edit).toHaveText(label);
    await expect(control(page, "menuitem", "move-favorite")).toBeVisible();
    await expect(control(page, "menuitem", "remove-node")).toBeVisible();
    await edit.click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await control(dialog, "button", "cancel").click();
    await expect(dialog).toHaveCount(0);
    await expect(favorite).toBeFocused();
  });
}
