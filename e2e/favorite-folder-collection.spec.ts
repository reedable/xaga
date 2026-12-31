import type { Locator, Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  libraryFilter,
  openArticle,
  reader,
  selectFilter,
  setSidebarVisible,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";
const wood = "Making room for a workshop";

const heading = (page: Page, id: string) =>
  page.locator(`[data-group-heading="${id}"]`);
const chevron = (page: Page, id: string) =>
  heading(page, id).locator("[aria-expanded]");
const count = (page: Page, id: string) =>
  heading(page, id).locator("[data-collection-count]");
const openRow = (page: Page, id: string) =>
  heading(page, id).locator('[aria-current="true"]');
const markAll = (page: Page) =>
  control(page, "menuitem", "collection-mark-all-read");
const title = (page: Page) =>
  page.getByTestId("entity-list-header").getByTestId("all-items");
const allItems = (page: Page) => control(page, "button", "all-items");

/** Click the name, as a person would, whatever element holds it. */
const openFolder = (page: Page, id: string, name: string) =>
  heading(page, id).getByText(name, { exact: true }).click();

async function chooseDestination(page: Page, folder: string) {
  const dialog = page.getByRole("dialog");
  await control(dialog, "combobox", "favorite-location").selectOption(
    `group:${folder}`
  );
  await dialog.getByRole("button", { name: /^(Save|Add)$/ }).click();
  await expect(dialog).toHaveCount(0);
}

async function addFavorite(
  page: Page,
  section: string,
  name: string,
  folder: string
) {
  await control(page, "button", `sidebar-${section}-toggle`).click();
  await control(page, "list", `sidebar-${section}-list`)
    .getByRole("button", { name, exact: true })
    .click({ button: "right" });
  await control(page, "menuitem", "collection-favorite").click();
  await chooseDestination(page, folder);
}

async function addArticle(page: Page, name: string, folder: string) {
  await articleButton(page, name).click({ button: "right" });
  await page.getByRole("menuitem", { name: /^Add to Favorites/ }).click();
  await chooseDestination(page, folder);
}

async function load(page: Page) {
  await page.goto("/?scenario=favorite-destination");
  await waitForCaptureReady(page);
  await expect(heading(page, "work")).toBeVisible();
}

/**
 * Work holds a Feed and a Site that both list the garden and water articles, and
 * the folder Notes, which holds a Topic that lists the workshop article.
 */
async function start(page: Page) {
  await load(page);
  await addFavorite(page, "feeds", "Field notes", "work");
  await addFavorite(page, "sites", "fieldnotes.example", "work");
  await addFavorite(page, "topics", "Making things", "notes-one");
  await control(page, "button", "sidebar-favorites-toggle").click();
  await expect(heading(page, "work")).toBeVisible();
}

async function expectAllItemsOpen(page: Page) {
  await expect(allItems(page)).toHaveAttribute("aria-current", "true");
}

async function clickCenter(page: Page, target: Locator) {
  const box = (await target.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}

test.describe("new behavior", () => {
  test("the name opens the folder and lists each article once", async ({
    page,
  }) => {
    await start(page);
    await openFolder(page, "work", "Work");
    await expect(title(page)).toHaveText("Work");
    await expect(openRow(page, "work")).toHaveCount(1);
    await expect(allItems(page)).not.toHaveAttribute("aria-current", /.*/);
    for (const article of [garden, water, wood])
      await expect(articleButton(page, article)).toHaveCount(1);
    // Opening it neither collapses nor expands it.
    await expect(chevron(page, "work")).toHaveAttribute(
      "aria-expanded",
      "true"
    );
  });

  test("the count opens the folder", async ({ page }) => {
    await start(page);
    await clickCenter(page, count(page, "work"));
    await expect(title(page)).toHaveText("Work");
    await expect(chevron(page, "work")).toHaveAttribute(
      "aria-expanded",
      "true"
    );
  });

  test("a folder inside another opens on its own", async ({ page }) => {
    await start(page);
    await openFolder(page, "notes-one", "Notes");
    await expect(title(page)).toHaveText("Notes");
    await expect(openRow(page, "notes-one")).toHaveCount(1);
    await expect(openRow(page, "work")).toHaveCount(0);
    await expect(articleButton(page, wood)).toHaveCount(1);
    await expect(articleButton(page, garden)).toHaveCount(0);
  });

  test("the list is grouped by date and has no sort button", async ({
    page,
  }) => {
    await start(page);
    await openFolder(page, "work", "Work");
    await expect(title(page)).toHaveText("Work");
    await expect(
      page
        .getByTestId("entity-list-scroller")
        .getByRole("heading", { level: 3 })
    ).toHaveText("Thursday, January 15");
    await expect(control(page, "button", "topic-sort")).toHaveCount(0);
  });

  test("a folder that was never opened counts each article once", async ({
    page,
  }) => {
    await start(page);
    await expectAllItemsOpen(page);
    for (const [filter, expected] of [
      ["all", "3"],
      ["unread", "2"],
      ["saved", "2"],
    ] as const) {
      await selectFilter(page, filter);
      await expect(count(page, "work")).toHaveAttribute(
        "data-collection-count",
        expected
      );
    }
    await expectAllItemsOpen(page);
  });

  test("the count stays the same when the folder opens and closes", async ({
    page,
  }) => {
    await start(page);
    const expectCount = () =>
      expect(count(page, "work")).toHaveAttribute("data-collection-count", "3");
    await expectCount();
    await openFolder(page, "work", "Work");
    await expect(title(page)).toHaveText("Work");
    await expectCount();
    await allItems(page).click();
    await expectAllItemsOpen(page);
    await expectCount();
  });

  test("the library filter counts and lists each match once", async ({
    page,
  }) => {
    await start(page);
    await libraryFilter(page).fill("garden for every");
    await page.keyboard.press("Escape");
    await expect(count(page, "work")).toHaveAttribute(
      "data-collection-count",
      "1"
    );
    await openFolder(page, "work", "Work");
    await expect(title(page)).toHaveText("Work");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await expect(articleButton(page, water)).toHaveCount(0);
  });

  test("a favorite article is listed and counted", async ({ page }) => {
    await load(page);
    await addArticle(page, garden, "personal");
    await expect(count(page, "personal")).toHaveAttribute(
      "data-collection-count",
      "1"
    );
    await openFolder(page, "personal", "Personal");
    await expect(title(page)).toHaveText("Personal");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await expect(articleButton(page, water)).toHaveCount(0);
  });

  test("Mark All as Read marks the folder without opening it", async ({
    page,
  }) => {
    await start(page);
    await selectFilter(page, "unread");
    await expect(count(page, "work")).toHaveCount(1);
    await heading(page, "work")
      .getByText("Work", { exact: true })
      .click({ button: "right" });
    await expect(markAll(page)).toHaveText("Mark All as Read");
    await markAll(page).click();
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expectAllItemsOpen(page);
    // Nothing is left to count, here or in All Items.
    await expect(count(page, "work")).toHaveCount(0);
    await expect(
      allItems(page).locator("xpath=..").locator("[data-collection-count]")
    ).toHaveCount(0);
    await heading(page, "work")
      .getByText("Work", { exact: true })
      .click({ button: "right" });
    await expect(markAll(page)).toBeDisabled();
  });

  test("Mark All as Read leaves unread what the library filter hides", async ({
    page,
  }) => {
    await start(page);
    await libraryFilter(page).fill("garden for every");
    await page.keyboard.press("Escape");
    await expect(heading(page, "work")).toBeVisible();
    await heading(page, "work")
      .getByText("Work", { exact: true })
      // The whole row was disabled during filtering before the name opened the folder.
      .click({ button: "right", force: true });
    await expect(markAll(page)).toBeEnabled();
    await markAll(page).click();
    await libraryFilter(page).fill("");
    await page.keyboard.press("Escape");
    await selectFilter(page, "unread");
    await expect(count(page, "work")).toHaveAttribute(
      "data-collection-count",
      "1"
    );
  });

  test("a read-only library opens a folder and marks nothing", async ({
    page,
  }) => {
    await page.goto("/?scenario=read-only&fixture=favorite-groups");
    await control(
      page.getByRole("dialog"),
      "button",
      "continue-read-only"
    ).click();
    await waitForCaptureReady(page);
    await openFolder(page, "research", "Research");
    await expect(title(page)).toHaveText("Research");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await heading(page, "research")
      .getByText("Research", { exact: true })
      .click({ button: "right" });
    await expect(markAll(page)).toBeDisabled();
  });

  test("the keyboard reaches the chevron and the name separately", async ({
    page,
  }) => {
    await start(page);
    await chevron(page, "work").focus();
    await page.keyboard.press("Enter");
    await expect(chevron(page, "work")).toHaveAttribute(
      "aria-expanded",
      "false"
    );
    await expectAllItemsOpen(page);
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");
    await expect(title(page)).toHaveText("Work");
    await expect(chevron(page, "work")).toHaveAttribute(
      "aria-expanded",
      "false"
    );
  });

  test("deleting the open folder opens All Items and keeps the article", async ({
    page,
  }) => {
    await start(page);
    await openFolder(page, "work", "Work");
    await expect(title(page)).toHaveText("Work");
    await openArticle(page, garden);
    await heading(page, "work")
      .getByText("Work", { exact: true })
      .click({ button: "right" });
    await control(page, "menuitem", "remove-node").click();
    await control(page, "button", "confirm-delete").click();
    await expect(heading(page, "work")).toHaveCount(0);
    await expectAllItemsOpen(page);
    await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
      garden
    );
  });

  test("the open folder follows what is added to it and keeps what is removed", async ({
    page,
  }) => {
    await load(page);
    await addFavorite(page, "feeds", "Field notes", "work");
    await control(page, "button", "sidebar-favorites-toggle").click();
    await openFolder(page, "work", "Work");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await expect(articleButton(page, wood)).toHaveCount(0);
    await addFavorite(page, "topics", "Making things", "notes-one");
    await expect(articleButton(page, wood)).toHaveCount(1);
    await control(page, "button", "sidebar-favorites-toggle").click();
    await expect(count(page, "work")).toHaveAttribute(
      "data-collection-count",
      "3"
    );

    await control(page, "button", "sidebar-topics-toggle").click();
    await control(page, "list", "sidebar-topics-list")
      .getByRole("button", { name: "Making things", exact: true })
      .click({ button: "right" });
    await control(page, "menuitem", "collection-favorite").click();
    const dialog = page.getByRole("dialog");
    await control(dialog, "button", "remove-favorite").click();
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await expect(dialog).toHaveCount(0);
    await control(page, "button", "sidebar-favorites-toggle").click();
    await expect(count(page, "work")).toHaveAttribute(
      "data-collection-count",
      "2"
    );
    await expect(articleButton(page, wood)).toHaveCount(1);
    await selectFilter(page, "unread");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await expect(articleButton(page, wood)).toHaveCount(0);
  });

  test("Back and Forward return to the folder", async ({ page }) => {
    await start(page);
    await openFolder(page, "work", "Work");
    await openArticle(page, garden);
    await allItems(page).click();
    await openArticle(page, water);
    await control(page, "button", "back").click();
    await expect(title(page)).toHaveText("Work");
    await expect(openRow(page, "work")).toHaveCount(1);
    await expect(articleButton(page, wood)).toHaveCount(1);
    await control(page, "button", "forward").click();
    await expectAllItemsOpen(page);
  });

  test("the restored startup view returns to the folder", async ({ page }) => {
    await page.goto("/?scenario=startup-view-folder&fixture=favorite-groups");
    await expect(title(page)).toHaveText("Research");
    await expect(articleButton(page, garden)).toHaveCount(1);
    await page.evaluate(() =>
      window.dispatchEvent(new Event("capture:finish-startup"))
    );
    await expect(openRow(page, "research")).toHaveCount(1);
    await expect(title(page)).toHaveText("Research");
    await expect(articleButton(page, garden)).toHaveCount(1);
  });

  test("the selector in the list header opens a folder", async ({ page }) => {
    await start(page);
    await setSidebarVisible(page, false);
    await control(page, "combobox", "collection-selector").click();
    await page.getByRole("option", { name: "Work", exact: true }).click();
    await expect(control(page, "combobox", "collection-selector")).toHaveText(
      "Work"
    );
    await expect(articleButton(page, wood)).toHaveCount(1);
  });
});

test.describe("protection", () => {
  test("a favorite article that a Collection also lists counts once", async ({
    page,
  }) => {
    await load(page);
    await addArticle(page, garden, "work");
    await addFavorite(page, "feeds", "Field notes", "work");
    await control(page, "button", "sidebar-favorites-toggle").click();
    await expect(count(page, "work")).toHaveAttribute(
      "data-collection-count",
      "2"
    );
  });

  test("the chevron collapses and expands without opening the folder", async ({
    page,
  }) => {
    await start(page);
    const icon = heading(page, "work").locator("svg").first();
    for (const expanded of ["false", "true"]) {
      await clickCenter(page, icon);
      await expect(chevron(page, "work")).toHaveAttribute(
        "aria-expanded",
        expanded
      );
    }
    await expectAllItemsOpen(page);
    await expect(title(page)).toHaveText("All Items");
  });

  test("a favorite in a folder still opens only itself", async ({ page }) => {
    await start(page);
    await page
      .locator('[data-favorite-group="notes-one"]')
      .getByRole("button", { name: "Making things", exact: true })
      .click();
    await expect(title(page)).toHaveText("Making things");
    await expect(openRow(page, "notes-one")).toHaveCount(0);
    await expect(articleButton(page, garden)).toHaveCount(0);
  });

  test("a secondary click neither opens nor collapses a folder", async ({
    page,
  }) => {
    await start(page);
    await heading(page, "work")
      .getByText("Work", { exact: true })
      .click({ button: "right" });
    for (const item of [
      "add-group",
      "rename-group",
      "move-favorite",
      "remove-node",
    ])
      await expect(control(page, "menuitem", item)).toBeEnabled();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(chevron(page, "work")).toHaveAttribute(
      "aria-expanded",
      "true"
    );
    await expectAllItemsOpen(page);
  });
});
