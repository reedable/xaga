// Count changes update the Sidebar's numbers at once. Its order and its rows stay until
// the user changes the filter. Selecting a row moves nothing in it.
import type { Locator, Page } from "@playwright/test";
import {
  addFromSidebar,
  articleButton,
  chooseLibraryTag,
  control,
  expect,
  libraryFilter,
  measureInk,
  openArticle,
  selectFilter,
  setSidebarVisible,
  startCapture,
  test,
  testStart,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const workshop = "Making room for a workshop";

const section = (page: Page, name: string) =>
  control(page, "list", `sidebar-${name}-list`);

const row = (page: Page, list: string, name: string) =>
  section(page, list).getByRole("button", { name, exact: true });

/** The names in a section, in the order shown. */
const names = (page: Page, list: string) =>
  section(page, list).locator(".MuiListItemText-primary");

const openSection = (page: Page, name: string) =>
  control(page, "button", `sidebar-${name}-toggle`).click();

async function expectCount(
  page: Page,
  list: string,
  name: string,
  count: number
) {
  // The count sits beside the row's button, and zero shows no number.
  const shown = row(page, list, name)
    .locator("..")
    .locator("[data-collection-count]");
  if (count)
    await expect(shown).toHaveAttribute("data-collection-count", `${count}`);
  else await expect(shown).toHaveCount(0);
}

/** All Items counts the change, so the Sidebar has received it. */
async function expectAllItems(page: Page, count: number) {
  const shown = control(page, "button", "all-items")
    .locator("..")
    .locator("[data-collection-count]");
  if (count)
    await expect(shown).toHaveAttribute("data-collection-count", `${count}`);
  else await expect(shown).toHaveCount(0);
}

async function toggleRead(page: Page, title: string) {
  await articleButton(page, title).click({ button: "right" });
  await control(page, "menuitem", "article-toggle-read").click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

async function toggleTag(page: Page, title: string, tag: string) {
  await openArticle(page, title);
  await control(page, "tab", "inspector-tags").click();
  const chip = page
    .getByTestId("annotation-tags")
    .getByRole("button", { name: tag, exact: true });
  const pressed = await chip.getAttribute("aria-pressed");
  await chip.click();
  await expect(chip).not.toHaveAttribute("aria-pressed", pressed!);
}

async function markCollectionRead(page: Page, list: string, name: string) {
  await row(page, list, name).click({ button: "right" });
  await control(page, "menuitem", "collection-mark-all-read").click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

/** Under Unread, Projects holds two articles and Outdoors one. */
async function startWithTwoTags(page: Page) {
  await startCapture(page);
  await toggleTag(page, garden, "Projects");
  await toggleRead(page, garden);
  await toggleRead(page, workshop);
  await openSection(page, "tags");
  await selectFilter(page, "unread");
  await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);
  await expectCount(page, "tags", "Projects", 2);
  await expectCount(page, "tags", "Outdoors", 1);
}

test.describe("holds", () => {
  test("the order while articles are read, until the filter changes", async ({
    page,
  }) => {
    await startWithTwoTags(page);
    // Both now hold one unread article, which would sort them by name.
    await openArticle(page, workshop);
    await expectCount(page, "tags", "Projects", 1);
    await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);

    // Opening another Collection is not a filter change.
    await row(page, "tags", "Outdoors").click();
    await expect(row(page, "tags", "Outdoors")).toHaveAttribute(
      "aria-current",
      "true"
    );
    await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);

    await selectFilter(page, "all");
    await selectFilter(page, "unread");
    await expect(names(page, "tags")).toHaveText(["Outdoors", "Projects"]);
  });

  test("a Collection whose count reaches zero, until the filter changes", async ({
    page,
  }) => {
    await startCapture(page);
    await openSection(page, "topics");
    await selectFilter(page, "unread");
    await expect(names(page, "topics")).toHaveText(["Everyday discoveries"]);
    await row(page, "topics", "Everyday discoveries").click();
    await openArticle(page, garden);
    await expectAllItems(page, 1);
    await expectCount(page, "topics", "Everyday discoveries", 0);
    await expect(row(page, "topics", "Everyday discoveries")).toBeVisible();

    await control(page, "button", "all-items").click();
    await expect(row(page, "topics", "Everyday discoveries")).toBeVisible();

    await selectFilter(page, "all");
    await selectFilter(page, "unread");
    await expect(names(page, "topics")).toHaveCount(0);
  });

  for (const [list, name, left] of [
    ["topics", "Everyday discoveries", 1],
    ["feeds", "Field notes", 0],
    ["sites", "fieldnotes.example", 0],
    ["tags", "Outdoors", 1],
  ] as const)
    test(`a row under ${list} after Mark All as Read`, async ({ page }) => {
      await startCapture(page);
      await openSection(page, list);
      await selectFilter(page, "unread");
      await markCollectionRead(page, list, name);
      await expectAllItems(page, left);
      // The row and its number change together, so the number has to come first.
      await expectCount(page, list, name, 0);
      await expect(row(page, list, name)).toBeVisible();
    });

  test("a favorite whose count reaches zero", async ({ page }) => {
    await startCapture(page);
    await openSection(page, "topics");
    await row(page, "topics", "Everyday discoveries").click({
      button: "right",
    });
    await page.getByTestId("collection-favorite").click();
    const dialog = page.getByRole("dialog");
    await control(dialog, "combobox", "favorite-location").selectOption("root");
    await control(dialog, "button", "save-favorite").click();
    await expect(dialog).toHaveCount(0);
    await openSection(page, "favorites");
    await selectFilter(page, "unread");
    await expect(row(page, "favorites", "Everyday discoveries")).toBeVisible();
    await toggleRead(page, garden);
    await expectAllItems(page, 1);
    await expectCount(page, "favorites", "Everyday discoveries", 0);
    await expect(row(page, "favorites", "Everyday discoveries")).toBeVisible();
  });

  test("the order under Saved", async ({ page }) => {
    await startCapture(page);
    await openSection(page, "tags");
    await selectFilter(page, "saved");
    await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);
    await toggleTag(page, workshop, "Projects");
    await expectCount(page, "tags", "Projects", 1);
    await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);
  });

  test("a Collection that stops matching Filter library", async ({ page }) => {
    await startCapture(page);
    await chooseLibraryTag(page, "proj", "Projects");
    await openSection(page, "topics");
    await expect(names(page, "topics")).toHaveText(["Making things"]);
    await expectCount(page, "topics", "Making things", 1);
    await expectAllItems(page, 2);
    await toggleTag(page, workshop, "Projects");
    await expectAllItems(page, 1);
    await expectCount(page, "topics", "Making things", 0);
    await expect(row(page, "topics", "Making things")).toBeVisible();
  });

  test("the rows while the Sidebar is hidden and shown again", async ({
    page,
  }) => {
    await startCapture(page);
    await openSection(page, "topics");
    await selectFilter(page, "unread");
    await expect(row(page, "topics", "Everyday discoveries")).toBeVisible();
    await toggleRead(page, garden);
    await expectAllItems(page, 1);
    await expectCount(page, "topics", "Everyday discoveries", 0);
    await setSidebarVisible(page, false);
    await setSidebarVisible(page, true);
    await expectAllItems(page, 1);
    await expect(row(page, "topics", "Everyday discoveries")).toBeVisible();
  });

  test("the same order in the List View header while the Sidebar is hidden", async ({
    page,
  }) => {
    await startWithTwoTags(page);
    await openArticle(page, workshop);
    await expectCount(page, "tags", "Projects", 1);
    await setSidebarVisible(page, false);
    await control(page, "combobox", "collection-selector").click();
    await expect(
      page.getByRole("option", { name: /^(Projects|Outdoors)/ })
    ).toHaveText([/^Projects/, /^Outdoors/]);
  });
});

// Every kind of Collection keeps the articles that the user read while it is open.
test.describe("an open Collection keeps a read article after", () => {
  for (const [list, name] of [
    ["feeds", "Field notes"],
    ["topics", "Everyday discoveries"],
    ["sites", "fieldnotes.example"],
    ["tags", "Outdoors"],
    ["history", "Today"],
    ["favorites", "Fixture folder"],
  ] as const) {
    async function readInOpenCollection(page: Page) {
      await page.addInitScript(() => {
        // The reader's sandboxed frame has no storage.
        if (window === window.top)
          localStorage.setItem("capture-reading-history", "true");
      });
      await page.clock.install({ time: testStart });
      await startCapture(page);
      if (list === "history") {
        // Only a visited article that is unread again is listed under Unread.
        await openArticle(page, garden);
        await toggleRead(page, garden);
      }
      if (list === "favorites") {
        await addFromSidebar(page, "create-smart-folder");
        const dialog = page.getByRole("dialog");
        await dialog.locator('input[name="smart-folder-name"]').fill(name);
        await dialog.locator('button[type="submit"]').click();
        await expect(dialog).toHaveCount(0);
      }
      const toggle = control(page, "button", `sidebar-${list}-toggle`);
      if ((await toggle.getAttribute("aria-pressed")) !== "true")
        await toggle.click();
      await selectFilter(page, "unread");
      await row(page, list, name).click();
      await expect(row(page, list, name)).toHaveAttribute(
        "aria-current",
        "true"
      );
      await openArticle(page, garden);
      await expect(articleButton(page, garden)).toBeVisible();
    }

    test(`an index notification in ${list}`, async ({ page }) => {
      await readInOpenCollection(page);
      // Any saved change reaches the index. Adding a tag is one the user can see.
      await toggleTag(page, garden, "Projects");
      // Pass the debounce of the index notification.
      await page.clock.runFor(1000);
      await expect(articleButton(page, garden)).toBeVisible();
    });

    test(`a Feed refresh in ${list}`, async ({ page }) => {
      await readInOpenCollection(page);
      const refresh = control(
        page.locator("[data-library-toolbar]"),
        "button",
        "refresh"
      );
      // The refresh ends only when the test moves the clock.
      await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1000));
      await refresh.click();
      await expect(refresh).toBeDisabled();
      await page.clock.runFor(1000);
      await expect(refresh).toBeEnabled();
      await expect(articleButton(page, garden)).toBeVisible();
    });
  }
});

test.describe("still", () => {
  test("updates a count at once", async ({ page }) => {
    await startWithTwoTags(page);
    await toggleRead(page, garden);
    await expectCount(page, "tags", "Projects", 1);
    await expectAllItems(page, 2);
  });

  test("sorts and hides when the filter changes", async ({ page }) => {
    await startCapture(page);
    await openSection(page, "tags");
    await expect(names(page, "tags")).toHaveText(["Outdoors", "Projects"]);
    await selectFilter(page, "saved");
    await expect(names(page, "tags")).toHaveText(["Projects", "Outdoors"]);
    await selectFilter(page, "unread");
    await expect(names(page, "tags")).toHaveText(["Outdoors"]);
  });

  test("shows a Feed as soon as the user adds it", async ({ page }) => {
    await startCapture(page);
    await openSection(page, "feeds");
    await selectFilter(page, "saved");
    await expect(names(page, "feeds")).toHaveText(["Field notes"]);
    await addFromSidebar(page, "add-feed");
    const dialog = page.getByRole("dialog").filter({ hasText: "Add Feed" });
    await control(dialog, "textbox", "feed-url").fill(
      "https://workshop.example/feed.xml"
    );
    await control(dialog, "textbox", "collection-name").fill("A workshop");
    await control(dialog, "button", "add").click();
    await expect(dialog).not.toBeVisible();
    await expect(row(page, "feeds", "A workshop")).toBeVisible();
  });
});

/** The left and right edges of each word and number in a row. */
function measureText(row: Locator) {
  return row.evaluate((node) => {
    const edges = [];
    const texts = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const range = document.createRange();
      range.selectNodeContents(texts.currentNode);
      const { left, right } = range.getBoundingClientRect();
      edges.push([texts.currentNode.textContent, left, right]);
    }
    return edges;
  });
}

for (const filtering of [false, true]) {
  const when = filtering ? " while the library filter is on" : "";
  test(`selecting a Collection moves nothing in its row${when}`, async ({
    page,
  }) => {
    await startCapture(page);
    await openSection(page, "tags");
    if (filtering) {
      await libraryFilter(page).fill("o");
      await expect(section(page, "tags").locator("mark").first()).toBeVisible();
    }
    const button = section(page, "tags").getByRole("button").first();
    const item = button.locator("..");
    await expect(item.locator("[data-collection-count]")).toBeVisible();
    await expect(button).not.toHaveAttribute("aria-current", "true");
    const before = await measureText(item);
    await button.click();
    await expect(button).toHaveAttribute("aria-current", "true");
    expect(await measureText(item)).toEqual(before);
  });
}

test("opening a Favorites folder moves nothing in its row", async ({
  page,
}) => {
  await page.goto("/?scenario=sidebar-sticky");
  await waitForCaptureReady(page);
  const heading = page.locator("[data-group-heading]").first();
  const name = heading.locator("[class*='GroupTitle']");
  const before = await measureText(heading);
  await name.click();
  await expect(heading.locator('[aria-current="true"]')).toHaveCount(1);
  expect(await measureText(heading)).toEqual(before);
});

for (const theme of ["light", "dark"] as const) {
  test(`a selected Collection's name is heavier in ${theme}`, async ({
    page,
  }) => {
    // The weight comes from the macOS system font.
    test.skip(process.platform !== "darwin", "Needs the macOS system font");
    await startCapture(page, theme);
    const trash = control(page, "button", "trash");
    const text = ".MuiListItemText-primary";
    const plain = await measureInk(page, trash, text);
    await trash.click();
    await expect(trash).toHaveAttribute("aria-current", "true");
    expect(await measureInk(page, trash, text)).toBeGreaterThan(plain * 1.1);
  });
}
