import type { Locator, Page } from "@playwright/test";
import {
  control,
  expect,
  openArticle,
  reader,
  selectFilter,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";

const panel = (page: Page) => page.getByRole("complementary");

/** Records whether the system's menu would open for each right-click. */
async function watchSystemMenu(page: Page) {
  await page.evaluate(() =>
    window.addEventListener("contextmenu", (event) => {
      document.documentElement.dataset.systemMenu = String(
        !event.defaultPrevented
      );
    })
  );
}

async function expectSystemMenu(page: Page, opens: boolean) {
  const root = page.locator("html");
  await expect(root).toHaveAttribute("data-system-menu", String(opens));
  await expect(page.getByRole("menu")).toHaveCount(0);
  await root.evaluate((html) => delete html.dataset.systemMenu);
}

/** Right-clicks just inside a corner of `area`, where there must be no control or text. */
async function rightClickBlank(
  page: Page,
  area: Locator,
  corner: "top right" | "bottom right"
) {
  await expect(area).toBeVisible();
  const box = (await area.boundingBox())!;
  const point = {
    x: box.x + box.width - 6,
    y: corner === "top right" ? box.y + 6 : box.y + box.height - 6,
  };
  const blank = await page.evaluate(({ x, y }) => {
    const target = document.elementFromPoint(x, y);
    if (!target || target.closest("button, input, a, [role='button']"))
      return false;
    const range = document.createRange();
    return [...target.childNodes]
      .filter((node) => node.nodeType === Node.TEXT_NODE)
      .every((node) => {
        range.selectNodeContents(node);
        return [...range.getClientRects()].every(
          (rect) =>
            x < rect.left || x > rect.right || y < rect.top || y > rect.bottom
        );
      });
  }, point);
  expect(blank, "the point is blank").toBe(true);
  await page.mouse.click(point.x, point.y, { button: "right" });
}

async function selectText(text: Locator) {
  const selected = await text.evaluate((element) => {
    getSelection()!.selectAllChildren(element);
    return String(getSelection());
  });
  expect(selected.trim()).not.toBe("");
}

async function open(page: Page) {
  await startCapture(page);
  await selectFilter(page, "all");
  await openArticle(page, garden);
  await watchSystemMenu(page);
}

test("blank space in the Inspector panel opens no menu", async ({ page }) => {
  await open(page);
  const inspector = panel(page);
  await rightClickBlank(page, inspector.getByRole("heading"), "top right");
  await expectSystemMenu(page, false);

  for (const view of ["related", "topics", "tags"]) {
    await control(inspector, "tab", `inspector-${view}`).click();
    await rightClickBlank(
      page,
      inspector.getByRole("tabpanel"),
      "bottom right"
    );
    await expectSystemMenu(page, false);
  }

  // Beside a group's heading, among the tags.
  await rightClickBlank(
    page,
    control(inspector, "group", "annotation-tags"),
    "top right"
  );
  await expectSystemMenu(page, false);
});

test("blank space opens no menu while text elsewhere is selected", async ({
  page,
}) => {
  await open(page);
  const inspector = panel(page);
  await control(inspector, "tab", "inspector-tags").click();
  await selectText(inspector.getByRole("heading"));
  await rightClickBlank(page, inspector.getByRole("tabpanel"), "bottom right");
  await expectSystemMenu(page, false);
});

test("blank space in the Inspector drawer opens no menu", async ({ page }) => {
  await open(page);
  await reader(page).locator("article p").first().click({ clickCount: 3 });
  await control(page, "button", "violet").click();
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-tags").click();
  await rightClickBlank(page, drawer.getByRole("tabpanel"), "bottom right");
  await expectSystemMenu(page, false);
  // The row that holds the drawer's heading and its Close button.
  await rightClickBlank(
    page,
    drawer.getByRole("heading").locator("xpath=.."),
    "top right"
  );
  await expectSystemMenu(page, false);
});

test("tabs and rows without a menu of their own open no menu", async ({
  page,
}) => {
  await open(page);
  const inspector = panel(page);
  const topics = control(inspector, "tab", "inspector-topics");
  await topics.click();
  // WebKit selects a label that it can on a right-click, and shows its text menu.
  // Chromium does not, so check that the label cannot be selected.
  await expect(topics).toHaveCSS("user-select", "none");
  await topics.click({ button: "right" });
  await expectSystemMenu(page, false);
  await inspector
    .getByRole("list")
    .getByRole("button")
    .first()
    .click({ button: "right" });
  await expectSystemMenu(page, false);
});

// Protection: these pass today and must keep passing.
test("the tag field and selected text keep the system's menu", async ({
  page,
}) => {
  await open(page);
  const inspector = panel(page);
  await control(inspector, "tab", "inspector-tags").click();
  await control(inspector, "textbox", "tag-search").click({ button: "right" });
  await expectSystemMenu(page, true);

  // In WebKit, a right-click on a word selects it first. Chromium may not.
  const heading = inspector.getByRole("heading");
  await selectText(heading);
  await heading.click({ button: "right" });
  await expectSystemMenu(page, true);
});

test("a tag keeps Xaga's menu, and its dialog's field the system's", async ({
  page,
}) => {
  await open(page);
  const inspector = panel(page);
  await control(inspector, "tab", "inspector-tags").click();
  await inspector
    .getByRole("button", { name: "Projects", exact: true })
    .click({ button: "right" });
  await expect(page.getByRole("menu")).toBeVisible();
  await page.getByRole("menuitem").first().click();
  const field = page.getByRole("dialog").getByRole("textbox").first();
  await field.click({ button: "right" });
  await expectSystemMenu(page, true);
});
