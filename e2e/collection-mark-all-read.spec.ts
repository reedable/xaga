import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  libraryFilter,
  selectFilter,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

const markAll = (page: Page) =>
  control(page, "menuitem", "collection-mark-all-read");

const row = (page: Page, section: string, name: string) =>
  control(page, "list", `sidebar-${section}-list`).getByRole("button", {
    name,
    exact: true,
  });

/** The unread count beside All Items, which is hidden at zero. */
async function expectUnread(page: Page, count: number) {
  await selectFilter(page, "unread");
  const shown = control(page, "button", "all-items")
    .locator("xpath=..")
    .locator("[data-collection-count]");
  if (count)
    await expect(shown).toHaveAttribute("data-collection-count", `${count}`);
  else await expect(shown).toHaveCount(0);
}

test("marks a Collection's articles without opening it", async ({ page }) => {
  await startCapture(page);
  await expectUnread(page, 2);
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-topics-toggle").click();
  const topic = row(page, "topics", "Everyday discoveries");
  await topic.click({ button: "right" });
  await expect(markAll(page)).toHaveText("Mark All as Read");
  await markAll(page).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(topic).toBeFocused();
  await expect(topic).not.toHaveAttribute("aria-current", /.*/);
  await expect(control(page, "button", "all-items")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await expectUnread(page, 1);

  // It has nothing left to mark.
  await selectFilter(page, "all");
  await topic.focus();
  await page.keyboard.press("ContextMenu");
  await expect(markAll(page)).toBeDisabled();
});

for (const [section, name] of [
  ["feeds", "Field notes"],
  ["sites", "fieldnotes.example"],
] as const) {
  test(`marks a row under ${section}`, async ({ page }) => {
    await startCapture(page);
    await control(page, "button", `sidebar-${section}-toggle`).click();
    await row(page, section, name).click({ button: "right" });
    await markAll(page).click();
    await expectUnread(page, 0);
  });
}

test("marks All Items from the keyboard and keeps the open list", async ({
  page,
}) => {
  await startCapture(page);
  await expectUnread(page, 2);
  await control(page, "button", "all-items").focus();
  await page.keyboard.press("ContextMenu");
  await expect(page.getByRole("menuitem")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expectUnread(page, 0);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toBeVisible();
});

test("offers Imported a menu and Trash none", async ({ page }) => {
  await startCapture(page);
  await control(page, "button", "imported").click({ button: "right" });
  await expect(markAll(page)).toBeEnabled();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await control(page, "button", "trash").click({ button: "right" });
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("leaves unread what the library filter hides", async ({ page }) => {
  await startCapture(page);
  await libraryFilter(page).fill("garden for every");
  await page.keyboard.press("Escape");
  await expect(articleButton(page, water)).toHaveCount(0);
  await control(page, "button", "all-items").click({ button: "right" });
  await markAll(page).click();
  await libraryFilter(page).fill("");
  await page.keyboard.press("Escape");
  await expectUnread(page, 1);
});

test("reports what it could not mark and keeps the rest", async ({ page }) => {
  await page.goto("/?scenario=mark-read-failure");
  await waitForCaptureReady(page);
  await control(page, "button", "all-items").click({ button: "right" });
  await markAll(page).click();
  await expect(page.getByRole("alert")).toHaveCount(1);
  await expectUnread(page, 1);
});
