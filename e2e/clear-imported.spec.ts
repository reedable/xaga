import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  openArticle,
  selectFilter,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

/** Starts with both articles imported, as if from two bookmarks files. */
async function startWithImports(page: Page, readOnly = false) {
  await page.addInitScript(() => {
    // The reader's sandboxed frame has no storage.
    if (window !== window.top) return;
    localStorage.setItem(
      "capture-imports",
      JSON.stringify({
        garden: "2026-12-24T10:00:00.000Z",
        water: "2026-12-26T10:00:00.000Z",
      })
    );
  });
  if (readOnly) {
    await page.goto("/?scenario=read-only");
    await control(
      page.getByRole("dialog"),
      "button",
      "continue-read-only"
    ).click();
    await waitForCaptureReady(page);
  } else {
    await startCapture(page);
  }
  await selectFilter(page, "all");
}

const imported = (page: Page) => control(page, "button", "imported");
const footerClear = (page: Page) => control(page, "button", "clear-imported");
const menuClear = (page: Page) =>
  control(page, "menuitem", "imported-row-clear");
const confirm = (page: Page) =>
  control(page.getByRole("dialog"), "button", "confirm-clear-imported");

async function expectCleared(page: Page) {
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByText("No imported articles")).toBeVisible();
}

test("the list's footer clears Imported and keeps the articles", async ({
  page,
}) => {
  await startWithImports(page);
  await imported(page).click();
  await openArticle(page, garden);
  await expect(footerClear(page)).toHaveText("Clear All Imported…");
  await expect(footerClear(page)).toHaveAttribute("data-variant", "normal");
  await expect(control(page, "button", "mark-all-read")).toBeVisible();
  await footerClear(page).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toHaveAccessibleName("Clear all imported?");
  await expect(dialog).toContainText(
    "2 articles will be removed from Imported. They will stay in your library"
  );
  await expect(confirm(page)).toHaveText("Clear All Imported");
  await confirm(page).click();
  await expectCleared(page);

  // The open article stays open, and nothing went to Trash.
  await expect(page.getByTestId("entry-reader")).toBeVisible();
  await control(page, "button", "all-items").click();
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toBeVisible();
  await control(page, "button", "trash").click();
  await expect(page.getByText("Trash is empty")).toBeVisible();
});

test("the menu of the Imported row clears it without opening it", async ({
  page,
}) => {
  await startWithImports(page);
  await imported(page).click({ button: "right" });
  await expect(menuClear(page)).toHaveText("Clear All Imported…");
  await menuClear(page).click();
  await confirm(page).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await imported(page).click();
  await expectCleared(page);

  // Nothing is left to clear.
  await footerClear(page).click();
  await expect(confirm(page)).toBeDisabled();
});

test("clearing from the row's menu empties the open list", async ({ page }) => {
  await startWithImports(page);
  await imported(page).click();
  await expect(articleButton(page, water)).toBeVisible();
  await imported(page).click({ button: "right" });
  await menuClear(page).click();
  await confirm(page).click();
  await expectCleared(page);
});

test("Cancel keeps the articles in Imported", async ({ page }) => {
  await startWithImports(page);
  await imported(page).click();
  await footerClear(page).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Cancel" })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toBeVisible();
});

for (const place of ["footer", "Sidebar menu"]) {
  test(`the ${place} keeps the articles that the filter hides`, async ({
    page,
  }) => {
    await startWithImports(page);
    await imported(page).click();
    await openArticle(page, garden);
    await control(page, "button", "all-items").click();
    await selectFilter(page, "unread");
    await imported(page).click();
    await expect(articleButton(page, water)).toBeVisible();
    await expect(articleButton(page, garden)).toHaveCount(0);
    if (place === "footer") {
      await footerClear(page).click();
    } else {
      await imported(page).click({ button: "right" });
      await menuClear(page).click();
    }
    const dialog = page.getByRole("dialog");
    await expect(dialog).toContainText(
      "1 article will be removed from Imported. It will stay in your library"
    );
    await expect(dialog).toContainText(
      "1 article hidden by the current filter will stay in Imported."
    );
    await confirm(page).click();
    await expect(dialog).toHaveCount(0);
    await expect(articleButton(page, water)).toHaveCount(0);
    await selectFilter(page, "all");
    await expect(articleButton(page, garden)).toBeVisible();
    await expect(articleButton(page, water)).toHaveCount(0);
  });
}

test("a read-only library cannot clear Imported", async ({ page }) => {
  await startWithImports(page, true);
  await imported(page).click();
  await expect(footerClear(page)).toBeDisabled();
  await imported(page).click({ button: "right" });
  await expect(menuClear(page)).toBeDisabled();
});

test("only Imported offers to clear it", async ({ page }) => {
  await startWithImports(page);
  for (const id of ["all-items", "trash"]) {
    await control(page, "button", id).click();
    await expect(page.getByTestId("list-footer")).toBeVisible();
    await expect(footerClear(page)).toHaveCount(0);
    await control(page, "button", id).click({ button: "right" });
    await expect(page.getByRole("menuitem").first()).toBeVisible();
    await expect(menuClear(page)).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
  }
});

test("Imported still marks all as read from both places", async ({ page }) => {
  await startWithImports(page);
  await imported(page).click({ button: "right" });
  await expect(
    control(page, "menuitem", "collection-mark-all-read")
  ).toBeEnabled();
  await page.keyboard.press("Escape");
  await imported(page).click();
  await expect(control(page, "button", "mark-all-read")).toBeEnabled();
});
