import type { Page } from "@playwright/test";
import {
  articleButton,
  selectFilterFromMenu,
  control,
  expect,
  openArticle,
  reader,
  setSidebarVisible,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

function bookmarkEditor(page: Page) {
  const opener = control(page, "button", "bookmark-toggle");
  const dialog = control(page, "dialog", "bookmark-palette");
  return {
    opener,
    dialog,
    field: control(dialog, "textbox", "article-comment"),
  };
}

test("saves and clears a comment on an unbookmarked article", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  const { opener, dialog, field } = bookmarkEditor(page);
  await opener.focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toBeVisible();
  await expect(field).toHaveAccessibleName(/\S/);
  await page.keyboard.press("Tab");
  await expect(field).toBeFocused();
  await field.fill("Garden observations");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();

  await openArticle(page, water);
  await opener.click();
  await expect(field).toHaveValue("");
  await field.fill("Discard this draft");
  await field.press("Escape");
  await expect(field).toHaveValue("");
  await field.press("Tab");
  await page.keyboard.press("Escape");

  await openArticle(page, garden);
  await opener.click();
  await expect(field).toHaveValue("Garden observations");
  await expect(dialog.locator('[aria-pressed="true"]')).toHaveCount(0);
  await field.fill("");
  await page.mouse.click(5, 5);
  await expect(dialog).toHaveCount(0);
  await opener.click();
  await expect(field).toHaveValue("");
});

test("a comment makes an article Saved, and clearing it keeps the open list", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, water);
  const { opener, dialog, field } = bookmarkEditor(page);
  await selectFilterFromMenu(page, "saved");
  await expect(articleButton(page, water)).toHaveCount(0);

  await selectFilterFromMenu(page, "all");
  await openArticle(page, water);
  await opener.click();
  await field.fill("Follow this upstream");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await selectFilterFromMenu(page, "saved");
  await expect(articleButton(page, water)).toBeVisible();

  await articleButton(page, water).click();
  await opener.click();
  await field.fill("");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(articleButton(page, water)).toBeVisible();

  await selectFilterFromMenu(page, "all");
  await selectFilterFromMenu(page, "saved");
  await expect(articleButton(page, water)).toHaveCount(0);
});

test("keeps article and passage comments separate and preserves comments through color changes", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  const { opener, dialog, field } = bookmarkEditor(page);
  await opener.click();
  await field.fill("Whole article comment");
  await control(dialog, "button", "green").click();
  await opener.click();
  await expect(field).toHaveValue("Whole article comment");
  await expect(control(dialog, "button", "green")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(dialog, "button", "blue").click();
  await opener.click();
  await expect(field).toHaveValue("Whole article comment");
  await expect(control(dialog, "button", "blue")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await control(dialog, "button", "delete-marking").click();
  await control(dialog, "button", "confirm-delete-marking").click();

  await reader(page).locator("article p").first().click({ clickCount: 3 });
  await control(page, "button", "blue").click();
  const passage = control(page, "textbox", "annotation-comment");
  await expect(passage).toHaveValue("");
  await passage.fill("Passage comment");
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  for (const id of ["related", "topics", "tags"])
    await expect(control(drawer, "tab", `inspector-${id}`)).toBeVisible();
  await expect(drawer.getByRole("tab")).toHaveCount(3);
  await control(drawer, "button", "close-details").click();
  await expect(passage).toHaveValue("Passage comment");

  await opener.click();
  await expect(field).toHaveValue("Whole article comment");
  await expect(dialog.locator('[aria-pressed="true"]')).toHaveCount(0);
  await page.keyboard.press("Escape");
  const inlineTabs = page.getByRole("tablist").filter({
    has: control(page, "tab", "inspector-related"),
  });
  await expect(inlineTabs.getByRole("tab")).toHaveCount(3);
});

test("read-only libraries show saved comments and colors in both pop-ups", async ({
  page,
}) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await setSidebarVisible(page, false);
  await selectFilterFromMenu(page, "all");
  await openArticle(page, "Making room for a workshop");
  const { opener, dialog, field } = bookmarkEditor(page);
  await opener.click();
  await expect(field).toHaveValue("Notes from the workshop visit.");
  await expect(field).toHaveJSProperty("readOnly", true);
  await expect(control(dialog, "button", "yellow")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  for (const button of await dialog.getByRole("button").all())
    await expect(button).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();

  await reader(page).locator("mark").first().click();
  const passage = control(page, "textbox", "annotation-comment");
  await expect(passage).toHaveJSProperty("readOnly", true);
  await expect(passage).toHaveValue(
    "A useful starting point for my next project."
  );
  await expect(control(page, "button", "yellow")).toBeDisabled();
});
