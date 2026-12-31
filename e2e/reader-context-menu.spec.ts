import type { Page } from "@playwright/test";
import {
  control,
  expect,
  openArticle,
  reader,
  selectFilter,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

const item = (page: Page, id: string) => control(page, "menuitem", id);
const view = (page: Page, id: "summary" | "reader") =>
  control(page, "menuitemradio", `article-view-${id}`);

/** The item for the Inspector where it fits beside the article. */
const inspectorItem = (page: Page) =>
  control(page, "menuitemcheckbox", "article-details");

/** A point in the article's side margin, where there is nothing but the page. */
const margin = { x: 4, y: 300 };

async function rightClickBlank(page: Page) {
  const tag = await reader(page)
    .locator("html")
    .evaluate(
      (_, { x, y }) => document.elementFromPoint(x, y)?.tagName,
      margin
    );
  expect(["HTML", "BODY"]).toContain(tag);
  await page
    .getByTestId("entry-reader")
    .click({ button: "right", position: margin });
}

async function selectTitle(page: Page) {
  const selected = await reader(page)
    .getByRole("heading", { level: 1 })
    .evaluate((title) => {
      getSelection()!.selectAllChildren(title);
      return String(getSelection());
    });
  expect(selected.trim()).toBe(garden);
}

async function open(page: Page, title = garden) {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, title);
}

/** Records whether the app replaced the system's menu for the next right-click. */
async function watchSystemMenu(page: Page) {
  const root = reader(page).locator("html");
  await root.evaluate((html) =>
    window.addEventListener("contextmenu", (event) => {
      html.dataset.systemMenu = String(!event.defaultPrevented);
    })
  );
  return root;
}

test("blank space offers the Toolbar's actions at the pointer", async ({
  page,
}) => {
  await open(page);
  const root = await watchSystemMenu(page);
  await rightClickBlank(page);
  await expect(root).toHaveAttribute("data-system-menu", "false");
  for (const id of [
    "back",
    "forward",
    "refresh",
    "original-site",
    "open-browser",
    "show-qr",
    "favorite-toggle",
    "toggle-read",
    "bookmark-toggle",
    "move-article-to-trash",
    "search",
  ])
    await expect(item(page, id)).toBeVisible();
  await expect(view(page, "reader")).toBeVisible();
  await expect(view(page, "summary")).toBeVisible();
  await expect(inspectorItem(page)).toHaveAttribute("aria-checked", "true");

  const frame = (await page.getByTestId("entry-reader").boundingBox())!;
  const menu = (await page
    .getByRole("menu")
    .locator("xpath=ancestor-or-self::*[contains(@class, 'MuiPaper-root')][1]")
    .boundingBox())!;
  expect(menu.x).toBeCloseTo(frame.x + margin.x, 0);

  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(page.getByTestId("entry-reader")).toBeFocused();
});

test("blank space offers the actions while text elsewhere is selected", async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  await rightClickBlank(page);
  await expect(item(page, "open-browser")).toBeVisible();
});

test("the menu's actions do what the Toolbar's do", async ({ page }) => {
  await open(page);
  await openArticle(page, water);
  await rightClickBlank(page);
  await expect(item(page, "forward")).toBeDisabled();
  await item(page, "back").click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );

  const selector = page.getByTestId("article-view");
  await rightClickBlank(page);
  await expect(view(page, "reader")).toHaveAttribute("aria-checked", "true");
  await view(page, "summary").click();
  await expect(selector.locator("input")).toHaveValue("summary");

  await rightClickBlank(page);
  const before = await item(page, "toggle-read").textContent();
  await item(page, "toggle-read").click();
  await rightClickBlank(page);
  await expect(item(page, "toggle-read")).not.toHaveText(before!);

  await item(page, "bookmark-toggle").click();
  await expect(control(page, "dialog", "bookmark-palette")).toBeVisible();
});

test("Article Details does what the Toolbar's button does", async ({
  page,
}) => {
  await open(page);
  const panel = page.getByRole("complementary", { name: "Article details" });
  await rightClickBlank(page);
  await inspectorItem(page).click();
  await expect(panel).toHaveCount(0);
  await rightClickBlank(page);
  await expect(inspectorItem(page)).toHaveAttribute("aria-checked", "false");
  await inspectorItem(page).click();
  await expect(panel).toBeVisible();

  // In a narrower pane, it opens the drawer and has no checked state.
  await page.setViewportSize({ width: 900, height: 900 });
  await rightClickBlank(page);
  await item(page, "article-details").click();
  await expect(
    page.getByRole("dialog", { name: "Article details" })
  ).toBeVisible();
});

test("an article in Trash offers Restore in place of its other actions", async ({
  page,
}) => {
  await open(page);
  await rightClickBlank(page);
  await expect(item(page, "move-article-to-trash")).toBeEnabled();
  await item(page, "move-article-to-trash").click();
  await expect(control(page, "button", "restore-article")).toBeVisible();

  await rightClickBlank(page);
  await expect(item(page, "restore-article")).toBeEnabled();
  for (const id of [
    "refresh",
    "open-browser",
    "toggle-read",
    "bookmark-toggle",
    "move-article-to-trash",
  ])
    await expect(item(page, id)).toHaveCount(0);
  await expect(inspectorItem(page)).toHaveAttribute("aria-checked", "true");
  await item(page, "restore-article").click();
  await expect(control(page, "button", "share")).toBeVisible();
});

test("a read-only library disables what the Toolbar disables", async ({
  page,
}) => {
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await openArticle(page, garden);
  await rightClickBlank(page);
  for (const id of [
    "refresh",
    "favorite-toggle",
    "toggle-read",
    "move-article-to-trash",
  ])
    await expect(item(page, id)).toBeDisabled();
  await expect(item(page, "open-browser")).toBeEnabled();
});

// Protection: these pass before the menu exists and must keep passing.
test("selected text, links, and images keep the system's menu", async ({
  page,
}) => {
  await page.goto("/?scenario=section-links");
  await openArticle(page, garden);
  const root = await watchSystemMenu(page);
  const keepsSystemMenu = async () => {
    await expect(root).toHaveAttribute("data-system-menu", "true");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await root.evaluate((html) => delete html.dataset.systemMenu);
  };

  await reader(page)
    .getByRole("link", { name: "Jump to the end" })
    .click({ button: "right" });
  await keepsSystemMenu();

  await root.evaluate(() => {
    const image = document.createElement("img");
    image.alt = "Added by the test";
    image.width = image.height = 40;
    image.src =
      "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    document.querySelector("article")!.prepend(image);
  });
  await reader(page)
    .getByAltText("Added by the test")
    .click({ button: "right" });
  await keepsSystemMenu();

  // In WebKit, a right-click on a word selects it first. Chromium may not.
  await selectTitle(page);
  await reader(page)
    .getByRole("heading", { level: 1 })
    .click({ button: "right", position: { x: 40, y: 15 } });
  await keepsSystemMenu();
});
